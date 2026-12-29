//! Daftar wilayah bertingkat (Provinsi > Kab/Kota > Kecamatan > Kelurahan/Desa) dari wilayah.id.
//! Di-cache 90 hari; cache lama dipakai kalau server gagal. Port core/wilayah.py.
use crate::net;
use serde_json::{json, Value};

/// (kode, nama)
pub type Daftar = Vec<(String, String)>;

fn urai(v: &Value) -> Option<Daftar> {
    let ambil = |x: &Value| Some((x[0].as_str()?.to_string(), x[1].as_str()?.to_string()));
    let d: Daftar = v.as_array()?.iter().filter_map(ambil).collect();
    (!d.is_empty()).then_some(d)
}

fn muat(jenis: &str, kode: Option<&str>) -> Result<Daftar, String> {
    let nama = kode.map_or(format!("wilayah_{jenis}.json"), |k| format!("wilayah_{jenis}_{k}.json"));
    if let Some(d) = net::cache_read(&nama, Some(90.0)).as_ref().and_then(urai) {
        return Ok(d);
    }
    let jalur = kode.map_or(format!("{jenis}.json"), |k| format!("{jenis}/{k}.json"));
    let server = || -> Result<Daftar, String> {
        let j = net::get_json(&format!("https://wilayah.id/api/{jalur}"), &[], 20, 2)?;
        let baris = j["data"].as_array().ok_or("Daftar wilayah tidak terbaca")?;
        let baris: Vec<Value> = baris.iter().map(|d| json!([d["code"], d["name"]])).collect();
        let v = Value::Array(baris);
        net::cache_write(&nama, &v);
        Ok(urai(&v).unwrap_or_default())
    };
    server().or_else(|e| net::cache_read(&nama, None).as_ref().and_then(urai).ok_or(e))
}

pub fn provinsi() -> Result<Daftar, String> {
    muat("provinces", None)
}
pub fn kabupaten(prov: &str) -> Result<Daftar, String> {
    muat("regencies", Some(prov))
}
pub fn kecamatan(kab: &str) -> Result<Daftar, String> {
    muat("districts", Some(kab))
}
pub fn kelurahan(kec: &str) -> Result<Daftar, String> {
    muat("villages", Some(kec))
}

/// '35.09.02' -> [35, 9, 2] sesuai kolom no_prop/no_kab/no_kec Dukcapil
pub fn kode_dukcapil(kode: &str) -> Option<[i64; 3]> {
    let v: Vec<i64> = kode.split('.').filter_map(|p| p.parse().ok()).collect();
    v.try_into().ok()
}
