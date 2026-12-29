//! Analisa satu titik toko: alamat, wilayah, penduduk, kriteria jalan & type perumahan.
//! Port core/lokasi.py (aturan kriteria jalan dijelaskan di sana).
use crate::density::{self, d_seg, hypot, rapikan, Xy};
use crate::esri::{self, teks, Cari};
use crate::geo::LocalProj;
use crate::penduduk::{self, Wilayah};
use crate::pycompat::{py_float, py_strip, py_title};
use crate::{net, osm, Log};
use serde_json::Value;
use std::collections::HashSet;
use std::thread;

const HERE_URL: &str =
    "https://gis.dukcapil.kemendagri.go.id/arcgis/rest/services/Jalan_baru/MapServer/2/query";
const HERE_FIELDS: &str = "st_name,func_class,speed_cat,fr_spd_lim,to_spd_lim,lane_cat,dir_travel,\
multidigit,ref_in_id,nref_in_id";
/// meter: lebih jauh dari ini dianggap tidak ada U-Turn
const JARAK_UTURN: f64 = 100.0;
/// motor / 5 menit: jalan ber-separator seramai ini bisa dianggap Hilir Mudik
const RAMAI: i64 = 250;

fn bulat5(x: f64) -> i64 {
    5 * density::bulat(x / 5.0)
}

struct Ruas {
    name: String,
    fc: i64,
    sc: i64,
    lim: i64,
    lajur: i64,
    arah: char,
    kembar: bool,
    nodes: HashSet<String>,
    jarak: f64,
    vek: Xy,
    panjang: f64,
    src: &'static str,
}

impl Ruas {
    /// Lengkapi jarak ke toko dan arah gerak kendaraan di titik terdekat
    fn ukur(mut self, xy: &[Xy]) -> Ruas {
        (self.jarak, self.vek) = (1e9, (1.0, 0.0));
        for w in xy.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d = d_seg((0.0, 0.0), a, b);
            if d < self.jarak {
                let l = hypot(b.0 - a.0, b.1 - a.1);
                let l = if l == 0.0 { 1.0 } else { l };
                (self.jarak, self.vek) = (d, ((b.0 - a.0) / l, (b.1 - a.1) / l));
            }
        }
        if self.arah == 'T' {
            self.vek = (-self.vek.0, -self.vek.1); // arah gerak berlawanan dengan urutan titik
        }
        self.panjang = density::panjang(xy);
        self
    }
}

/// `int(x)` Python untuk angka / teks; kosong, 0, dan null -> None
fn int_isi(v: &Value) -> Option<i64> {
    let n = v.as_i64().or_else(|| v.as_f64().map(|x| x as i64));
    n.or_else(|| v.as_str()?.trim().parse().ok()).filter(|n| *n != 0)
}

fn param_titik(lat: f64, lon: f64, radius: i64) -> Vec<(&'static str, String)> {
    vec![
        ("geometry", format!("{},{}", py_float(lon), py_float(lat))),
        ("geometryType", "esriGeometryPoint".into()),
        ("inSR", "4326".into()),
        ("distance", radius.to_string()),
        ("units", "esriSRUnit_Meter".into()),
        ("spatialRel", "esriSpatialRelIntersects".into()),
        ("f", "json".into()),
    ]
}

fn here(lat: f64, lon: f64, radius: i64) -> Result<Vec<Ruas>, String> {
    let mut p = param_titik(lat, lon, radius);
    p.extend([
        ("outSR", "4326".into()),
        ("outFields", HERE_FIELDS.into()),
        ("returnGeometry", "true".into()),
    ]);
    let d = net::get_json(HERE_URL, &p, 40, 1)?;
    let proj = LocalProj::new(lat, lon);
    let mut out = vec![];
    for f in d["features"].as_array().into_iter().flatten() {
        let a = &f["attributes"];
        let pts = osm::titik_jalur(&f["geometry"]["paths"][0]);
        if pts.len() < 2 {
            continue;
        }
        let xy: Vec<Xy> = pts.into_iter().map(|t| proj.xy(t)).collect();
        let n = |k: &str| int_isi(&a[k]);
        let nodes = ["ref_in_id", "nref_in_id"].map(|k| &a[k]);
        let ada = |v: &&Value| !v.is_null() && v.as_f64() != Some(0.0) && v.as_str() != Some("");
        out.push(
            Ruas {
                name: py_strip(&teks(a, "st_name")).into(),
                fc: n("func_class").unwrap_or(5),
                sc: n("speed_cat").unwrap_or(7),
                lim: n("fr_spd_lim").or(n("to_spd_lim")).unwrap_or(0),
                lajur: n("lane_cat").unwrap_or(1),
                arah: teks(a, "dir_travel").chars().next().unwrap_or('B'),
                kembar: a["multidigit"] == "Y",
                nodes: nodes.into_iter().filter(ada).map(Value::to_string).collect(),
                src: "HERE",
                jarak: 0.0,
                vek: (0.0, 0.0),
                panjang: 0.0,
            }
            .ukur(&xy),
        );
    }
    Ok(out)
}

fn here_jumlah(lat: f64, lon: f64, radius: i64) -> i64 {
    let mut p = param_titik(lat, lon, radius);
    p.push(("returnCountOnly", "true".into()));
    net::get_json(HERE_URL, &p, 30, 1).ok().and_then(|d| int_isi(&d["count"])).unwrap_or(0)
}

fn dari_osm(lat: f64, lon: f64, radius: i64) -> Result<Vec<Ruas>, String> {
    let q = format!(
        "[out:json][timeout:25];way(around:{radius},{},{})[\"highway\"~\"^(motorway|trunk|primary|secondary|\
         tertiary|unclassified|residential|living_street|service|road)(_link)?$\"];out body geom;",
        py_float(lat),
        py_float(lon)
    );
    let proj = LocalProj::new(lat, lon);
    let mut out = vec![];
    for w in osm::overpass(&q, &|_| {})? {
        let g = w.geometry.unwrap_or_default();
        if g.len() < 2 {
            continue;
        }
        let t = |k: &str, d: &'static str| w.tags.get(k).map_or(d, |s| s.as_str());
        let hw = t("highway", "").replace("_link", "");
        let arah = match t("oneway", "no") {
            "yes" | "1" | "true" => 'F',
            "-1" => 'T',
            _ => 'B',
        };
        let lanes: i64 = t("lanes", "0").split(';').next().unwrap_or("").trim().parse().unwrap_or(0);
        let per_arah = if arah != 'B' { lanes as f64 } else { lanes as f64 / 2.0 };
        let lim: String = t("maxspeed", "").chars().filter(char::is_ascii_digit).collect();
        let (fc, sc) = match hw.as_str() {
            "motorway" => (1, 3),
            "trunk" => (1, 5),
            "primary" => (2, 6),
            "secondary" => (3, 6),
            "tertiary" => (4, 7),
            "service" => (5, 8),
            _ => (5, 7),
        };
        let xy: Vec<Xy> = g.iter().map(|p| proj.xy((p.lat, p.lon))).collect();
        out.push(
            Ruas {
                name: t("name", "").into(),
                fc,
                sc,
                lim: lim.parse().unwrap_or(0),
                lajur: if per_arah >= 4.0 { 3 } else if per_arah >= 2.0 { 2 } else { 1 },
                arah,
                kembar: t("dual_carriageway", "") == "yes",
                nodes: w.nodes.iter().map(i64::to_string).collect(),
                src: "OpenStreetMap",
                jarak: 0.0,
                vek: (0.0, 0.0),
                panjang: 0.0,
            }
            .ukur(&xy),
        );
    }
    Ok(out)
}

/// Ruas di depan toko: jalan bernama & lebih besar dalam 40 m didahulukan, kalau tidak ada yang terdekat
fn depan_toko(ruas: &[Ruas]) -> Option<&Ruas> {
    let dekat = ruas.iter().filter(|s| s.jarak <= 40.0).min_by(|a, b| {
        (a.name.is_empty(), a.fc).cmp(&(b.name.is_empty(), b.fc)).then(a.jarak.total_cmp(&b.jarak))
    });
    let sisa = || ruas.iter().filter(|s| s.jarak <= 80.0).min_by(|a, b| a.jarak.total_cmp(&b.jarak));
    dekat.or_else(sisa)
}

fn dot(a: Xy, b: Xy) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// Jalan 2 jalur terpisah + U-Turn dalam JARAK_UTURN -> (dua_jalur, jarak U-Turn)
fn separator(depan: &Ruas, ruas: &[Ruas]) -> (bool, Option<f64>) {
    if depan.arah == 'B' {
        return (false, None);
    }
    let sejalur = |s: &Ruas| s.arah != 'B' && s.name == depan.name && dot(s.vek, depan.vek) > 0.5;
    let seberang = |s: &Ruas| {
        s.arah != 'B' && s.name == depan.name && dot(s.vek, depan.vek) < -0.5 && s.jarak <= depan.jarak + 80.0
    };
    if !ruas.iter().any(seberang) {
        return (false, None); // jalan satu arah biasa
    }
    let gabung = |f: &dyn Fn(&Ruas) -> bool| -> HashSet<&String> {
        ruas.iter().filter(|s| f(s)).flat_map(|s| &s.nodes).collect()
    };
    let (na, nb) = (gabung(&sejalur), gabung(&seberang));
    let kena = |s: &Ruas, n: &HashSet<&String>| s.nodes.iter().any(|x| n.contains(x));
    let uturn = ruas
        .iter()
        .filter(|s| !sejalur(s) && !seberang(s) && s.panjang <= 60.0 && s.jarak <= JARAK_UTURN)
        .filter(|s| kena(s, &na) && kena(s, &nb))
        .map(|s| s.jarak)
        .min_by(f64::total_cmp);
    (true, uturn)
}

/// Traffic motor (5 menit) & speed motor (km/jam) dari ciri jalan + keramaian sekitar
fn estimasi(s: &Ruas, kepadatan: f64, n300: i64, dua_jalur: bool) -> (i64, i64) {
    let fu = (0.9 + 0.38 * (kepadatan.max(50.0) / 1000.0).log10()).clamp(0.65, 1.45);
    let fl = (0.85 + 0.30 * (n300.max(5) as f64 / 40.0).log10()).clamp(0.75, 1.30);
    let lajur = match s.lajur {
        2 => 1.3,
        3 => 1.6,
        _ => 1.0,
    };
    let trafik = match s.fc {
        1 => 320.0,
        2 => 250.0,
        3 => 180.0,
        4 => 115.0,
        _ => 55.0,
    } * lajur
        * fu
        * fl
        * if dua_jalur { 1.15 } else { 1.0 };
    let mut dasar = match s.sc {
        1 => 70,
        2 => 65,
        3 => 60,
        4 => 50,
        5 => 45,
        6 => 40,
        8 => 20,
        _ => 30,
    };
    if s.lim != 0 {
        dasar = dasar.min(s.lim + 10);
    }
    if lajur > 1.0 || dua_jalur {
        dasar += 5;
    }
    let speed = dasar as f64 * (1.12 - 0.30 * (fu * fl - 0.8)).clamp(0.70, 1.15);
    (bulat5(trafik).max(20), bulat5(speed).max(10))
}

fn pusat_kota(lat: f64, lon: f64, w: &Wilayah) -> Option<(String, Xy)> {
    let kab = w.kab.to_uppercase();
    let nm = py_title(py_strip(&re!(r"^(KAB\.|KABUPATEN|KOTA)\s*").sub(&kab, "")));
    let kantor = if kab.starts_with("KOTA") { "Balai Kota" } else { "Kantor Bupati" };
    let kata = nm.to_lowercase();
    let kata = kata.split_whitespace().next().unwrap_or("");
    for t in [format!("Alun-Alun {nm}"), format!("{kantor} {nm}")] {
        for x in esri::cari(lat, lon, 80000.0, Cari::Kata(&t)).unwrap_or_default() {
            let nama = teks(&x, "name");
            if nama.to_lowercase().contains(kata) {
                return Some((nama, (x["lat"].as_f64()?, x["lon"].as_f64()?)));
            }
        }
    }
    None
}

#[derive(Clone, Default, Debug)]
pub struct KriteriaJalan {
    pub nama: String,
    pub kelas: &'static str,
    pub traffic: i64,
    pub speed: i64,
    pub jalur: &'static str,
    pub separator: &'static str,
    pub sumber: String,
    pub alasan: String,
}

/// Data jalan sekitar titik; tidak tergantung wilayah & penduduk, jadi diambil lebih dulu.
struct DataJalan {
    ruas: Vec<Ruas>,
    n300: i64,
}

fn data_jalan(lat: f64, lon: f64, log: Log) -> DataJalan {
    thread::scope(|s| {
        let n300 = s.spawn(|| here_jumlah(lat, lon, 300));
        let mut ruas = here(lat, lon, 160).unwrap_or_default();
        if depan_toko(&ruas).is_none() {
            log("  Data jalan HERE tidak ada di sekitar titik, memakai OpenStreetMap...".into());
            ruas = dari_osm(lat, lon, 160).unwrap_or_default();
        }
        DataJalan { ruas, n300: n300.join().unwrap_or(0) }
    })
}

fn kriteria_jalan(lat: f64, lon: f64, w: &Wilayah, kepadatan: f64, d: DataJalan) -> KriteriaJalan {
    let depan = depan_toko(&d.ruas);
    let mut nama = depan.map_or(String::new(), |s| rapikan(&s.name));
    if nama.is_empty() {
        nama = esri::nama_jalan(lat, lon).map_or(String::new(), |x| rapikan(&x.0));
    }
    let Some(depan) = depan else {
        return KriteriaJalan {
            nama,
            kelas: "Jalan Alternatif",
            traffic: 50,
            speed: 25,
            jalur: "Hilir Mudik",
            separator: "Tidak ada",
            sumber: "tidak ada data jalan, nilai perkiraan minimum".into(),
            alasan: "Tidak ada ruas jalan dalam 80 m dari titik.".into(),
        };
    };
    let n300 = match d.n300 {
        0 => d.ruas.iter().filter(|s| s.jarak <= 160.0).count() as i64 * 3,
        n => n,
    };
    let (dua, uturn) = separator(depan, &d.ruas);
    let dua = dua || depan.kembar;
    let (traffic, speed) = estimasi(depan, kepadatan, n300, dua);
    let mut catatan = vec![];
    let jalur = if !dua && depan.arah == 'B' {
        catatan.push("jalan dua arah tanpa separator".to_string());
        "Hilir Mudik"
    } else if let (true, Some(u), true) = (dua, uturn, traffic >= RAMAI) {
        catatan.push(format!("jalan ramai ber-separator, U-Turn {} m", u as i64));
        "Hilir Mudik"
    } else {
        catatan.push(match (dua, uturn) {
            (true, Some(u)) => format!("jalan 2 jalur terpisah, U-Turn {} m", u as i64),
            (true, None) => format!("jalan 2 jalur terpisah, tidak ada U-Turn dalam {JARAK_UTURN} m"),
            _ => "jalan satu arah".into(),
        });
        match pusat_kota(lat, lon, w) {
            Some((nama, titik)) => {
                let menuju = dot(depan.vek, LocalProj::new(lat, lon).xy(titik)) >= 0.0;
                let kata = if menuju { "menuju" } else { "menjauhi" };
                catatan.push(format!("arus di sisi toko {kata} {nama}"));
                if menuju { "Berangkat" } else { "Pulang" }
            }
            None => {
                catatan.push("pusat kota tidak ditemukan, periksa manual".into());
                "Berangkat"
            }
        }
    };
    let lajur = match depan.lajur {
        1 => "1 lajur",
        2 => "2-3 lajur",
        3 => "4+ lajur",
        _ => "",
    };
    KriteriaJalan {
        nama,
        kelas: match depan.fc {
            1 | 2 => "Jalan Utama",
            3 => "Sub Jalan Utama",
            _ => "Jalan Alternatif",
        },
        traffic,
        speed,
        jalur,
        separator: match (dua, uturn) {
            (true, Some(_)) => "Ada + U-Turn",
            (true, None) => "Tidak ada U-Turn",
            _ => "Tidak ada",
        },
        sumber: format!("data jalan {}", depan.src),
        alasan: format!("{lajur}/arah · {}", catatan.join(" · ")),
    }
}

/// Pemukiman / Perumnas / Subsidi / Komersil dari perumahan terdekat (radius 500 m)
fn type_perumahan(lat: f64, lon: f64) -> (&'static str, String) {
    let semua = esri::cari(lat, lon, 500.0, Cari::Kategori("Residential Area")).unwrap_or_default();
    let hasil: Vec<(String, f64)> = semua
        .iter()
        .map(|h| (teks(h, "name"), h["dist"].as_f64().unwrap_or(0.0)))
        .filter(|h| {
            re_i!(r"(perum|griya|residen|cluster|regency|villa|graha|bumi|komplek|town)").is_match(&h.0)
        })
        .collect();
    let Some((nm, dist)) = hasil.iter().min_by(|a, b| a.1.total_cmp(&b.1)) else {
        return ("Pemukiman", "Tidak ada perumahan dalam radius 500 m (permukiman kampung)".into());
    };
    let komersil = re_i!(
        r"(cluster|residen|regency|town ?house|garden|estate|hills|park|city|mansion|village|graha|citra|royal|grand|green|valley|land)"
    );
    let t = if nm.to_lowercase().contains("perumnas") {
        "Perumnas"
    } else if komersil.is_match(nm) {
        "Komersil"
    } else {
        "Subsidi"
    };
    let lain = match hasil.len() - 1 {
        0 => String::new(),
        n => format!(", +{n} perumahan lain"),
    };
    (t, format!("Perumahan terdekat: {nm} ({} m){lain}", *dist as i64))
}

#[derive(Clone, Debug)]
pub struct Analisa {
    pub lat: f64,
    pub lon: f64,
    pub alamat: String,
    pub wilayah: Wilayah,
    pub penduduk: Value,
    pub jalan: KriteriaJalan,
    pub type_perumahan: &'static str,
    pub alasan_type: String,
}

pub fn analisa(lat: f64, lon: f64, log: Log) -> Result<Analisa, String> {
    thread::scope(|s| {
        // data yang tidak saling menunggu diambil bersamaan
        let jalan = s.spawn(move || data_jalan(lat, lon, log));
        let tipe = s.spawn(move || type_perumahan(lat, lon));
        log("Mendeteksi wilayah (Dukcapil)...".into());
        let w = penduduk::wilayah_dari_titik(lat, lon)?
            .ok_or("Wilayah tidak ditemukan untuk koordinat ini (di luar Indonesia?)")?;
        log("Mengambil jumlah penduduk kecamatan terbaru...".into());
        let p = penduduk::kecamatan(w.no)?;
        let luas = &p["luas_km2"];
        let luas = luas.as_f64().or_else(|| luas.as_str()?.trim().parse().ok()).unwrap_or(0.0);
        let jiwa = p["jumlah_penduduk"].as_f64().unwrap_or(0.0);
        let kepadatan = if luas == 0.0 { 1000.0 } else { jiwa / luas };
        log("Membaca data jalan depan toko...".into());
        let gagal = |_| "Data jalan tidak terbaca".to_string();
        let jalan = kriteria_jalan(lat, lon, &w, kepadatan, jalan.join().map_err(gagal)?);
        log("Mencari type perumahan sekitar...".into());
        let (type_perumahan, alasan_type) = tipe.join().map_err(gagal)?;
        let kab = py_title(&w.kab.replace("KAB.", "Kabupaten").replace("KOTA", "Kota"));
        let kec = format!("Kec. {}", py_title(&w.kec));
        let bagian = [jalan.nama.clone(), py_title(&w.kel), kec, kab, py_title(&w.prop)];
        let alamat = bagian.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ");
        Ok(Analisa { lat, lon, alamat, wilayah: w, penduduk: p, jalan, type_perumahan, alasan_type })
    })
}
