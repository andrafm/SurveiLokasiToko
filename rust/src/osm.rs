//! Bangunan, jalan dan tempat usaha dari OpenStreetMap (Overpass), plus jalan bernama dari GIS
//! Kemendagri (data HERE). Port core/osm.py.
use crate::density::{Jalan, Xy};
use crate::esri::{teks, Tempat};
use crate::net::{self, kunci};
use crate::pycompat::{py_float, py_strip};
use crate::{geo, Log};
use serde::Deserialize;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Mutex;

// overpass.openstreetmap.fr sering tidak menjawab -> dicoba paling akhir
const MIRRORS: [&str; 4] = [
    "https://overpass-api.de/api/interpreter",
    "https://maps.mail.ru/osm/tools/overpass/api/interpreter",
    "https://overpass.kumi.systems/api/interpreter",
    "https://overpass.openstreetmap.fr/api/interpreter",
];
const JALAN_KEMENDAGRI: &str =
    "https://gis.dukcapil.kemendagri.go.id/arcgis/rest/services/Jalan_baru/MapServer/2/query";
const SKIP_HW: &str = "motorway|motorway_link|steps|construction|proposed|platform|corridor|\
elevator|bridleway|cycleway|bus_stop|raceway|abandoned|razed";

#[derive(Deserialize, Clone, Copy)]
pub struct Titik {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Deserialize)]
pub struct Elemen {
    #[serde(rename = "type")]
    pub jenis: String,
    pub id: i64,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub center: Option<Titik>,
    pub geometry: Option<Vec<Titik>>,
    #[serde(default)]
    pub nodes: Vec<i64>,
    #[serde(default)]
    pub tags: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Jawaban {
    #[serde(default)]
    elements: Vec<Elemen>,
}

pub fn overpass(query: &str, log: Log) -> Result<Vec<Elemen>, String> {
    static TERAKHIR: Mutex<usize> = Mutex::new(0); // server yang terakhir berhasil dicoba lebih dulu
    let mut h = std::hash::DefaultHasher::new();
    query.hash(&mut h);
    let nama = format!("{:016x}", h.finish());
    if let Some(j) = net::peta_baca(&nama, 7).and_then(|t| serde_json::from_str::<Jawaban>(&t).ok()) {
        return Ok(j.elements);
    }
    let mut galat = String::new();
    for putaran in 0..3 {
        let awal = *kunci(&TERAKHIR);
        for i in (0..MIRRORS.len()).map(|i| (awal + i) % MIRRORS.len()) {
            let url = MIRRORS[i];
            match net::post_form(url, "data", query, 180) {
                Ok(t) if t.trim_start().starts_with('{') => match serde_json::from_str::<Jawaban>(&t) {
                    Ok(j) => {
                        *kunci(&TERAKHIR) = i;
                        // "remark" = server berhenti di tengah jalan, datanya mungkin tidak lengkap
                        if !t.contains("\"remark\"") {
                            net::peta_simpan(&nama, &t);
                        }
                        return Ok(j.elements);
                    }
                    Err(e) => galat = e.to_string(),
                },
                Ok(_) => galat = "server sibuk".into(),
                Err(e) => galat = e,
            }
            let nama = url.split('/').nth(2).unwrap_or(url);
            log(format!("  Server peta {nama} sibuk, mencoba server lain..."));
        }
        net::jeda(5.0 * f64::from(putaran + 1));
    }
    Err(format!("Semua server OpenStreetMap sibuk/gagal ({galat}). Coba lagi beberapa menit."))
}

pub struct Peta {
    pub bangunan: Vec<Xy>,
    pub jalan: Vec<Jalan>,
    pub poi: Vec<Tempat>,
}

/// dict Python: kunci yang muncul lagi menimpa isi, tempatnya tetap
struct Urut<T> {
    idx: HashMap<(String, i64), usize>,
    isi: Vec<T>,
}
impl<T> Urut<T> {
    fn baru() -> Self {
        Urut { idx: HashMap::new(), isi: vec![] }
    }
    fn taruh(&mut self, k: (String, i64), v: T) {
        match self.idx.get(&k) {
            Some(&i) => self.isi[i] = v,
            None => {
                self.idx.insert(k, self.isi.len());
                self.isi.push(v);
            }
        }
    }
}

/// Satu permintaan: bangunan (radius), jalan (radius+200 m), tempat usaha (radius_poi)
pub fn ambil(lat: f64, lon: f64, radius: i64, radius_poi: i64, log: Log) -> Result<Peta, String> {
    let (rj, rp) = (radius + 200, radius_poi);
    let a = format!("{},{}", py_float(lat), py_float(lon));
    let q = format!(
        r#"[out:json][timeout:170];
(way["building"](around:{radius},{a});relation["building"](around:{radius},{a}););
out center tags;
way["highway"]["highway"!~"^({SKIP_HW})$"](around:{rj},{a});
out tags geom;
(nwr["amenity"]["name"](around:{rp},{a});nwr["shop"]["name"](around:{rp},{a});
 nwr["office"]["name"](around:{rp},{a});nwr["craft"]["name"](around:{rp},{a});
 nwr["man_made"="works"](around:{rp},{a});nwr["industrial"](around:{rp},{a});
 nwr["landuse"="industrial"]["name"](around:{rp},{a});nwr["building"~"warehouse|industrial|factory"]["name"](around:{rp},{a}););
out center tags;"#
    );
    let (mut bangunan, mut poi, mut jalan) = (Urut::baru(), Urut::baru(), vec![]);
    for el in overpass(&q, log)? {
        let tags = el.tags;
        if let (true, Some(hw), Some(g)) = (el.jenis == "way", tags.get("highway"), &el.geometry) {
            if g.len() >= 2 {
                jalan.push(Jalan {
                    name: py_strip(tags.get("name").map_or("", |s| s)).to_string(),
                    highway: hw.clone(),
                    pts: g.iter().map(|p| (p.lat, p.lon)).collect(),
                });
            }
            continue;
        }
        let (y, x) = match (el.center, el.lat, el.lon) {
            (Some(c), _, _) => (c.lat, c.lon),
            (None, Some(y), Some(x)) => (y, x),
            _ => continue,
        };
        let k = (el.jenis, el.id);
        let dist = geo::dist_m(lat, lon, y, x);
        if tags.contains_key("building") && dist <= radius as f64 {
            bangunan.taruh(k.clone(), (y, x));
        }
        const USAHA: [&str; 8] =
            ["amenity", "shop", "office", "craft", "man_made", "industrial", "landuse", "building"];
        match tags.get("name") {
            Some(n) if !n.is_empty() && USAHA.iter().any(|u| tags.contains_key(*u)) => {
                let name = py_strip(n).to_string();
                poi.taruh(k, Tempat { name, lat: y, lon: x, dist, tags, ..Default::default() });
            }
            _ => {}
        }
    }
    poi.isi.retain(|p: &Tempat| p.dist <= rp as f64);
    Ok(Peta { bangunan: bangunan.isi, jalan, poi: poi.isi })
}

/// Ruas jalan bernama (data HERE) dari server Kemendagri. Gagal = daftar kosong / sebagian.
pub fn jalan_kemendagri(lat: f64, lon: f64, radius: i64) -> Vec<Jalan> {
    let b = geo::bbox(lat, lon, (radius + 300) as f64).map(py_float).join(",");
    let (mut out, mut offset) = (vec![], 0);
    while offset < 20000 {
        // server membatasi jumlah per permintaan -> ambil per halaman
        let p = [
            ("geometry", b.clone()),
            ("geometryType", "esriGeometryEnvelope".into()),
            ("inSR", "4326".into()),
            ("outSR", "4326".into()),
            ("spatialRel", "esriSpatialRelIntersects".into()),
            ("where", "st_name <> ' '".into()),
            ("outFields", "st_name".into()),
            ("returnGeometry", "true".into()),
            ("orderByFields", "objectid".into()),
            ("resultOffset", offset.to_string()),
            ("resultRecordCount", "1000".into()),
            ("f", "json".into()),
        ];
        let Ok(d) = net::get_json(JALAN_KEMENDAGRI, &p, 60, 1) else { break };
        let bag = d["features"].as_array().map_or(&[][..], |v| v);
        for f in bag {
            let nm = teks(&f["attributes"], "st_name");
            let nm = py_strip(&nm);
            if nm.is_empty() {
                continue;
            }
            for jalur in f["geometry"]["paths"].as_array().into_iter().flatten() {
                let pts = titik_jalur(jalur);
                if pts.len() >= 2 {
                    out.push(Jalan { name: nm.into(), highway: String::new(), pts });
                }
            }
        }
        if bag.is_empty() || d["exceededTransferLimit"].as_bool() != Some(true) {
            break;
        }
        offset += bag.len();
    }
    out
}

/// [[lon, lat], ...] -> [(lat, lon), ...]
pub fn titik_jalur(jalur: &serde_json::Value) -> Vec<Xy> {
    let v = jalur.as_array().into_iter().flatten();
    v.filter_map(|p| Some((p[1].as_f64()?, p[0].as_f64()?))).collect()
}
