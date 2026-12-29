//! ArcGIS World Geocoding (gratis tanpa API key), port core/esri.py.
//!
//! Server Esri hanya melayani sekitar 2 permintaan/detik per komputer; lebih dari itu ditolak
//! (HTTP 503). Karena itu maksimal 4 permintaan bersamaan, dicoba ulang, dan hasilnya di-cache.
use crate::net::{self, kunci};
use crate::pycompat::{py_float, py_strip};
use crate::{geo, Maju};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

const GC: &str = "https://geocode.arcgis.com/arcgis/rest/services/World/GeocodeServer";
const BERSAMAAN: usize = 4;
const PEKERJA: usize = BERSAMAAN + 2;
const CACHE_ALAMAT: &str = "esri_alamat.json";
const CACHE_JALAN: &str = "esri_jalan.json";
const UMUR_JALAN: f64 = 30.0 * 86400.0;
const CACHE_TEMPAT: &str = "esri_tempat.json";
const UMUR_TEMPAT: f64 = 7.0 * 86400.0;
const MAKS_TEMPAT: usize = 60;

static JATAH: Mutex<usize> = Mutex::new(BERSAMAAN);
static ADA_JATAH: Condvar = Condvar::new();

struct Jatah;
impl Jatah {
    fn ambil() -> Jatah {
        let mut n = kunci(&JATAH);
        while *n == 0 {
            n = ADA_JATAH.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        *n -= 1;
        Jatah
    }
}
impl Drop for Jatah {
    fn drop(&mut self) {
        *kunci(&JATAH) += 1;
        ADA_JATAH.notify_one();
    }
}

/// GET JSON ke Esri dengan batas bersamaan + coba ulang (503 / waktu habis)
fn minta(jalur: &str, p: &net::Param, detik: u64) -> Result<Value, String> {
    let mut galat = String::new();
    for i in 0..4 {
        {
            let _j = Jatah::ambil();
            match net::get_json(&format!("{GC}{jalur}"), p, detik, 0) {
                Ok(v) => return Ok(v),
                Err(e) => galat = e,
            }
        }
        net::jeda(f64::from(i + 1) + net::waktu().fract());
    }
    Err(galat)
}

/// Kerjakan `f(0..n)` dengan beberapa thread; hasil sesuai urutan.
pub fn serentak<T: Send>(n: usize, pekerja: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let no = AtomicUsize::new(0);
    let mut semua: Vec<(usize, T)> = std::thread::scope(|s| {
        let kerja = || {
            let mut v = vec![];
            loop {
                let i = no.fetch_add(1, Ordering::Relaxed);
                if i >= n {
                    return v;
                }
                v.push((i, f(i)));
            }
        };
        let t: Vec<_> = (0..pekerja.min(n)).map(|_| s.spawn(kerja)).collect();
        t.into_iter()
            .flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    semua.sort_by_key(|x| x.0);
    semua.into_iter().map(|x| x.1).collect()
}

pub fn teks(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or("").to_string()
}

// ------------------------------------------------------------------ nama jalan
/// {"lat,lon": [nama, y, x, waktu]}
static CJ: Mutex<Option<Map<String, Value>>> = Mutex::new(None);

fn cache_jalan<T>(f: impl FnOnce(&mut Map<String, Value>) -> T) -> T {
    let mut g = kunci(&CJ);
    f(g.get_or_insert_with(|| {
        let mut m = match net::cache_read(CACHE_JALAN, None) {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        let batas = net::waktu() - UMUR_JALAN;
        m.retain(|_, v| {
            v.as_array().is_some_and(|v| v.len() == 4 && v[3].as_f64().is_some_and(|t| t > batas))
        });
        m
    }))
}

/// Nama jalan dan lokasinya
pub type NamaJalan = Option<(String, (f64, f64))>;

/// Nama jalan terdekat dari titik dan lokasinya
pub fn nama_jalan(lat: f64, lon: f64) -> NamaJalan {
    let k = format!("{lat:.5},{lon:.5}");
    let v = match cache_jalan(|c| c.get(&k).cloned()) {
        Some(v) => v,
        None => {
            // gagal jaringan: jangan disimpan, coba lagi lain kali
            let (nm, loc) = nama_jalan_server(lat, lon).ok()?;
            let v = json!([nm, loc.map(|l| l.0), loc.map(|l| l.1), net::waktu()]);
            cache_jalan(|c| c.insert(k, v.clone()));
            v
        }
    };
    let nm = v[0].as_str().filter(|n| !n.is_empty())?;
    Some((nm.to_string(), (v[1].as_f64()?, v[2].as_f64()?)))
}

fn lokasi(lat: f64, lon: f64) -> String {
    format!("{},{}", py_float(lon), py_float(lat))
}

fn nama_jalan_server(lat: f64, lon: f64) -> Result<(String, Option<(f64, f64)>), String> {
    let p = [
        ("f", "json".into()),
        ("location", lokasi(lat, lon)),
        ("featureTypes", "StreetAddress,StreetName".into()),
        ("langCode", "id".into()),
    ];
    let d = minta("/reverseGeocode", &p, 20)?;
    let nm = teks(&d["address"], "Address");
    let loc = &d["location"];
    Ok(match (py_strip(&nm), loc["y"].as_f64(), loc["x"].as_f64()) {
        (n, Some(y), Some(x)) if !n.is_empty() => (n.to_string(), Some((y, x))),
        _ => (String::new(), None),
    })
}

/// Hasil `nama_jalan` untuk tiap titik (lat, lon), urutan sama
pub fn banyak_nama_jalan(titik: &[(f64, f64)], maju: Maju) -> Vec<NamaJalan> {
    let out = serentak(titik.len(), PEKERJA, |i| {
        let r = nama_jalan(titik[i].0, titik[i].1);
        maju();
        r
    });
    cache_jalan(|c| net::cache_write(CACHE_JALAN, &Value::Object(c.clone())));
    out
}

// ------------------------------------------------------------------ tempat usaha
#[derive(Clone, Default, Debug)]
pub struct Tempat {
    pub name: String,
    /// tipe Esri
    pub tipe: String,
    pub jalan: String,
    pub desa: String,
    pub kota: String,
    pub lat: f64,
    pub lon: f64,
    pub dist: f64,
    /// tag OpenStreetMap (kosong untuk tempat dari Esri)
    pub tags: HashMap<String, String>,
}

pub enum Cari<'a> {
    Kategori(&'a str),
    Kata(&'a str),
}

/// Cari tempat dalam radius. `Err` = jaringan gagal.
pub fn cari(lat: f64, lon: f64, radius: f64, apa: Cari) -> Result<Vec<Value>, String> {
    let b = geo::bbox(lat, lon, radius).map(py_float);
    let mut p = vec![
        ("f", "json".to_string()),
        ("location", lokasi(lat, lon)),
        ("searchExtent", b.join(",")),
        ("maxLocations", "50".into()),
        ("outFields", "PlaceName,Type,Place_addr,StName,Nbrhd,City,Subregion".into()),
        ("langCode", "id".into()),
    ];
    match apa {
        Cari::Kategori(k) => p.push(("category", k.into())),
        Cari::Kata(k) => {
            p.push(("category", "POI".into()));
            p.push(("singleLine", k.into()));
        }
    }
    let d = minta("/findAddressCandidates", &p, 30)?;
    let mut res = vec![];
    for c in d["candidates"].as_array().into_iter().flatten() {
        let at = &c["attributes"];
        let mut nm = teks(at, "PlaceName");
        if nm.is_empty() {
            nm = teks(c, "address");
        }
        let nm = py_strip(&nm);
        let l = &c["location"];
        let (Some(y), Some(x)) = (l["y"].as_f64(), l["x"].as_f64()) else { continue };
        let dist = geo::dist_m(lat, lon, y, x);
        if !nm.is_empty() && dist <= radius {
            res.push(json!({"name": nm, "type": teks(at, "Type"), "addr": teks(at, "Place_addr"),
                "jalan": teks(at, "StName"), "desa": teks(at, "Nbrhd"), "kec": teks(at, "City"),
                "kota": teks(at, "Subregion"), "lat": y, "lon": x, "dist": dist, "src": "Esri"}));
        }
    }
    Ok(res)
}

fn ke_tempat(v: &Value) -> Tempat {
    let angka = |k: &str| v[k].as_f64().unwrap_or(0.0);
    Tempat {
        name: teks(v, "name"),
        tipe: teks(v, "type"),
        jalan: teks(v, "jalan"),
        desa: teks(v, "desa"),
        kota: teks(v, "kota"),
        lat: angka("lat"),
        lon: angka("lon"),
        dist: angka("dist"),
        tags: HashMap::new(),
    }
}

// Dipilih dari uji 4 lokasi: pencarian yang tidak pernah menambah tempat baru dibuang.
const KATEGORI: [&str; 17] = [
    "Gas Station", "Bank", "Convenience Store", "Grocery", "Auto Maintenance", "Motorcycle Shop",
    "Auto Dealership", "Government Office", "Police Station", "Military Base", "Court House",
    "Post Office", "School", "College", "University", "Business Facility", "Warehouse",
];
const KATA: [&str; 20] = [
    "Pertamina", "AHASS", "Yamaha", "Suzuki Motor", "Bengkel Motor", "Variasi Motor", "Alfamart",
    "BRI", "BNI", "Bank Mandiri", "BTN", "Puskesmas", "SMK", "JNE", "J&T", "SiCepat",
    "Lion Parcel", "Kantor Pos", "Adira", "Pegadaian",
];
pub const JUMLAH_CARI: usize = KATEGORI.len() + KATA.len();

/// Jalan, desa, kota dari titik (reverse geocode, diingat)
pub fn alamat(lat: f64, lon: f64) -> [String; 3] {
    type Isi = HashMap<String, (f64, [String; 3])>; // "lat,lon" -> (waktu, alamat)
    static MEMO: Mutex<Option<Isi>> = Mutex::new(None);
    let k = format!("{lat:.5},{lon:.5}");
    let muat = || -> Isi {
        let v = net::cache_read(CACHE_ALAMAT, None).unwrap_or_default();
        let mut m: Isi = serde_json::from_value(v).unwrap_or_default();
        m.retain(|_, a| a.0 > net::waktu() - UMUR_JALAN);
        m
    };
    if let Some(a) = kunci(&MEMO).get_or_insert_with(muat).get(&k) {
        return a.1.clone();
    }
    let p = [("f", "json".into()), ("location", lokasi(lat, lon)), ("langCode", "id".into())];
    let d = minta("/reverseGeocode", &p, 20);
    let a = ["Address", "Neighborhood", "Subregion"]
        .map(|x| d.as_ref().map_or(String::new(), |d| teks(&d["address"], x)));
    let mut g = kunci(&MEMO);
    let m = g.get_or_insert_with(muat);
    m.insert(k, (net::waktu(), a.clone()));
    if d.is_ok() {
        // yang gagal jaringan (kosong) hanya diingat selama aplikasi terbuka
        let isi: HashMap<_, _> = m.iter().filter(|(_, a)| a.1.iter().any(|x| !x.is_empty())).collect();
        net::cache_write(CACHE_ALAMAT, &json!(isi));
    }
    a
}

/// Semua tempat usaha sekitar titik (kategori + kata kunci). Di-cache per lokasi selama 7 hari.
pub fn tempat_sekitar(lat: f64, lon: f64, radius: f64, maju: Maju) -> Arc<Vec<Tempat>> {
    let k = format!("{lat:.5},{lon:.5},{}", radius as i64);
    let baca = || match net::cache_read(CACHE_TEMPAT, None) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    let umur = |v: &Value| net::waktu() - v["t"].as_f64().unwrap_or(0.0);
    let siap = |v: &[Value]| Arc::new(v.iter().map(ke_tempat).collect::<Vec<_>>());
    if let Some(v) = baca().get(&k).filter(|v| umur(v) < UMUR_TEMPAT) {
        if let Some(d) = v["data"].as_array() {
            return siap(d);
        }
    }
    let gagal = AtomicBool::new(false);
    let out: Vec<Value> = serentak(JUMLAH_CARI, PEKERJA, |i| {
        let apa = match KATEGORI.get(i) {
            Some(c) => Cari::Kategori(c),
            None => Cari::Kata(KATA[i - KATEGORI.len()]),
        };
        let r = cari(lat, lon, radius, apa).unwrap_or_else(|_| {
            gagal.store(true, Ordering::Relaxed);
            vec![]
        });
        maju();
        r
    })
    .concat();
    let hasil = siap(&out);
    if !gagal.into_inner() {
        // hanya hasil lengkap yang disimpan ke disk
        let mut m = baca();
        m.retain(|_, v| umur(v) < UMUR_TEMPAT);
        m.insert(k, json!({"t": net::waktu(), "data": out}));
        while m.len() > MAKS_TEMPAT {
            let tua = m.iter().max_by(|a, b| umur(a.1).total_cmp(&umur(b.1))).map(|x| x.0.clone());
            tua.and_then(|t| m.shift_remove(&t));
        }
        net::cache_write(CACHE_TEMPAT, &Value::Object(m));
    }
    hasil
}
