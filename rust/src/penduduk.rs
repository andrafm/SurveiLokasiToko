//! Jumlah penduduk resmi dari GIS Dukcapil Kemendagri; layer terbaru dipilih otomatis.
//! Port core/penduduk.py.
use crate::esri::teks;
use crate::net::{self, kunci};
use crate::pycompat::py_float;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

const ROOT: &str = "https://gis.dukcapil.kemendagri.go.id/arcgis/rest/services";
/// Layer "_FIX" tidak bertanggal; isinya lebih baru dari 202401
const FIX_RANK: i64 = 202412;

/// (rank, nama layanan, url layer)
type Layer = (i64, String, String);

type Ingatan = HashMap<String, (Instant, Vec<Layer>)>;

/// Layer KEC / KEL, terbaru dulu. Diingat 6 jam & di disk (dipakai saat server sedang lambat).
fn layers(level: &str) -> Result<Vec<Layer>, String> {
    static MEM: LazyLock<Mutex<Ingatan>> = LazyLock::new(Default::default);
    if let Some((t, v)) = kunci(&MEM).get(level) {
        if t.elapsed().as_secs() < 6 * 3600 {
            return Ok(v.clone());
        }
    }
    let nama = format!("dukcapil_layer_{level}.json");
    let mut out = layers_server(level).unwrap_or_default();
    if !out.is_empty() {
        net::cache_write(&nama, &json!(out));
    } else {
        out = net::cache_read(&nama, None).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
        if out.is_empty() {
            return Err("Server Dukcapil tidak bisa diakses. Coba lagi beberapa saat.".into());
        }
    }
    kunci(&MEM).insert(level.into(), (Instant::now(), out.clone()));
    Ok(out)
}

fn rank_layer(nama: &str, level: &str) -> Option<i64> {
    let s = nama.strip_prefix("giskemendagri_sde_").unwrap_or(nama);
    let s = s.strip_prefix("AGR_VISUAL_")?.strip_prefix(level)?.strip_prefix('_')?;
    match s {
        "FIX" => Some(FIX_RANK),
        _ if s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit()) => s.parse().ok(),
        _ => None,
    }
}

fn layers_server(level: &str) -> Result<Vec<Layer>, String> {
    let f = [("f", "json".to_string())];
    let svc = net::get_json(ROOT, &f, 30, 2)?;
    let mut ada: Vec<(i64, String)> = vec![];
    for s in svc["services"].as_array().into_iter().flatten() {
        let nama = teks(s, "name");
        if let (Some(r), "MapServer") = (rank_layer(&nama, level), s["type"].as_str().unwrap_or("")) {
            if !ada.iter().any(|x| x.1 == nama) {
                ada.push((r, nama));
            }
        }
    }
    ada.sort_by_key(|x| -x.0);
    let info = crate::esri::serentak(ada.len(), 4, |i| {
        net::get_json(&format!("{ROOT}/{}/MapServer", ada[i].1), &f, 30, 2)
    });
    let url = |(r, nama): (i64, String), info: Result<Value, String>| {
        let id = info.ok()?["layers"][0]["id"].as_i64()?;
        let u = format!("{ROOT}/{nama}/MapServer/{id}");
        Some((r, nama, u))
    };
    Ok(ada.into_iter().zip(info).filter_map(|(a, i)| url(a, i)).collect())
}

fn atribut(d: &Value) -> Option<Map<String, Value>> {
    let a = d["features"].get(0)?["attributes"].as_object()?;
    Some(a.iter().map(|(k, v)| (k.to_lowercase(), v.clone())).collect())
}

fn bulat(v: Option<&Value>) -> Option<i64> {
    let v = v?;
    v.as_i64().or_else(|| v.as_f64().map(|x| x as i64)).or_else(|| v.as_str()?.trim().parse().ok())
}

/// `str(x)` Python untuk angka / teks dari JSON
pub fn py_teks(v: &Value) -> String {
    match v {
        Value::Number(n) if n.is_f64() => py_float(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => s.clone(),
        _ => v.to_string(),
    }
}

/// Data penduduk kecamatan (bentuknya sama dengan isi cache). Server mati -> cache terakhir.
pub fn kecamatan([prop, kab, kec]: [i64; 3]) -> Result<Value, String> {
    let nama_cache = format!("penduduk_kec_{prop}.{kab}.{kec}.json");
    let server = || -> Result<Value, String> {
        let mut gagal = None;
        for (rank, nama, url) in layers("KEC")? {
            let p = [
                ("where", format!("no_prop={prop} AND no_kab={kab} AND no_kec={kec}")),
                ("outFields", "*".into()),
                ("returnGeometry", "false".into()),
                ("f", "json".into()),
            ];
            let d = match net::get_json(&format!("{url}/query"), &p, 40, 2) {
                Ok(d) => d,
                Err(e) => {
                    gagal = Some(e); // satu layer gagal -> coba layer berikutnya
                    continue;
                }
            };
            let a = atribut(&d).unwrap_or_default();
            let Some(jml) = bulat(a.get("jumlah_penduduk")).filter(|n| *n != 0) else { continue };
            let periode = if rank == FIX_RANK {
                "Data terbaru Dukcapil".to_string()
            } else {
                format!("Periode {}-{:02}", rank / 100, rank % 100)
            };
            let ambil = |k: &str| a.get(k).cloned().unwrap_or(Value::Null);
            let res = json!({
                "kecamatan": ambil("nama_kec"), "kabupaten": ambil("nama_kab"), "jumlah_penduduk": jml,
                "jumlah_kk": ambil("jumlah_kk"), "luas_km2": ambil("luas_wilayah"),
                "kepadatan": ambil("kepadatan_penduduk"),
                "sumber": format!("Dukcapil Kemendagri - {periode} ({nama})"),
                "diambil": net::sekarang().tanggal_iso(),
            });
            net::cache_write(&nama_cache, &res);
            return Ok(res);
        }
        Err(gagal.unwrap_or("Kecamatan tidak ada di data Dukcapil".into()))
    };
    server().or_else(|e| {
        let mut lama = net::cache_read(&nama_cache, None).ok_or_else(|| e.clone())?;
        let s = format!("{} [cache {}, server gagal: {e}]", teks(&lama, "sumber"), teks(&lama, "diambil"));
        lama["sumber"] = s.into();
        Ok(lama)
    })
}

#[derive(Clone, Default, Debug)]
pub struct Wilayah {
    pub no: [i64; 3],
    pub prop: String,
    pub kab: String,
    pub kec: String,
    pub kel: String,
    pub kode_kec: String,
    pub kode_kel: String,
}

/// Deteksi prov/kab/kec/kel dari koordinat (poligon desa Dukcapil)
pub fn wilayah_dari_titik(lat: f64, lon: f64) -> Result<Option<Wilayah>, String> {
    for (_, _, url) in layers("KEL")? {
        let p = [
            ("geometry", format!("{},{}", py_float(lon), py_float(lat))),
            ("geometryType", "esriGeometryPoint".into()),
            ("inSR", "4326".into()),
            ("spatialRel", "esriSpatialRelIntersects".into()),
            (
                "outFields",
                "no_prop,no_kab,no_kec,no_kel,nama_prop,nama_kab,nama_kec,nama_kel,jumlah_penduduk".into(),
            ),
            ("returnGeometry", "false".into()),
            ("f", "json".into()),
        ];
        let Ok(d) = net::get_json(&format!("{url}/query"), &p, 40, 2) else { continue };
        // layer lama memakai nama kolom huruf besar (NO_PROP), layer baru huruf kecil
        let Some(a) = atribut(&d) else { continue };
        let no = |k: &str| bulat(a.get(k));
        let Some(prop) = no("no_prop") else { continue };
        let no3 = [prop, no("no_kab").unwrap_or(0), no("no_kec").unwrap_or(0)];
        let t = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let kode_kec = format!("{:02}.{:02}.{:02}", no3[0], no3[1], no3[2]);
        return Ok(Some(Wilayah {
            no: no3,
            prop: t("nama_prop"),
            kab: t("nama_kab"),
            kec: t("nama_kec"),
            kel: t("nama_kel"),
            kode_kel: format!("{kode_kec}.{}", no("no_kel").unwrap_or(0)),
            kode_kec,
        }));
    }
    Ok(None)
}
