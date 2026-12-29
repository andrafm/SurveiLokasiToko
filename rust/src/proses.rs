//! Density + faktor pendukung satu lokasi, dihitung sekali dan dipakai bersama oleh proses latar
//! belakang & tombol PROSES. Port `_hitung_semua`, `_sekali`, `_tempat` dari app.py.
use crate::density::{self, Info, Jalan, Zona};
use crate::esri::{self, Tempat};
use crate::faktor;
use crate::net::kunci;
use crate::osm::{self, Peta};
use crate::salin::fmt;
use crate::{geo, Log, Maju};
use std::collections::HashMap;
use std::hash::Hash;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};

pub const TAMBAH_HUNIAN_PCT: i64 = 10;
/// porsi kekurangan jalan bernama per zona di atas ini -> radius pencarian dinaikkan
const BATAS_GANG: f64 = 0.30;
const TAMBAH_RADIUS: i64 = 250;
const RADIUS_TEMPAT: i64 = 1000;

type Isi<V> = (Mutex<Option<Result<V, String>>>, Condvar);

/// Jalankan sekali per kunci; pemanggil lain dengan kunci sama menunggu hasil yang sama.
/// Yang gagal dibuang supaya bisa dicoba lagi.
pub struct Sekali<K, V>(Mutex<HashMap<K, Arc<Isi<V>>>>);

impl<K, V> Default for Sekali<K, V> {
    fn default() -> Self {
        Sekali(Mutex::new(HashMap::new()))
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Keadaan {
    Belum,
    Jalan,
    Selesai,
}

impl<K: Hash + Eq + Clone, V: Clone> Sekali<K, V> {
    pub fn ambil(&self, k: K, f: impl FnOnce() -> Result<V, String>) -> Result<V, String> {
        let mut g = kunci(&self.0);
        if let Some(s) = g.get(&k).cloned() {
            drop(g);
            let mut v = kunci(&s.0);
            loop {
                match &*v {
                    Some(r) => return r.clone(),
                    None => v = s.1.wait(v).unwrap_or_else(|e| e.into_inner()),
                }
            }
        }
        let s: Arc<Isi<V>> = Arc::new((Mutex::new(None), Condvar::new()));
        g.insert(k.clone(), s.clone());
        drop(g);
        let r = catch_unwind(AssertUnwindSafe(f)).unwrap_or(Err("Kesalahan di dalam aplikasi".into()));
        if r.is_err() {
            let mut g = kunci(&self.0);
            if g.get(&k).is_some_and(|x| Arc::ptr_eq(x, &s)) {
                g.remove(&k);
            }
        }
        *kunci(&s.0) = Some(r.clone());
        s.1.notify_all();
        r
    }
    pub fn keadaan(&self, k: &K) -> Keadaan {
        match kunci(&self.0).get(k) {
            None => Keadaan::Belum,
            Some(s) if kunci(&s.0).is_some() => Keadaan::Selesai,
            _ => Keadaan::Jalan,
        }
    }
    /// Buang hasil yang sudah selesai (hemat memori)
    pub fn bersihkan(&self) {
        kunci(&self.0).retain(|_, s| kunci(&s.0).is_none());
    }
}

pub struct Hasil {
    pub zona: [Zona; 4],
    pub info: Info,
    pub faktor: faktor::Hasil,
    pub bangunan: usize,
    pub radius: i64,
}

/// (lat, lon) 7 desimal, radius
pub type Kunci = (String, i64);
pub fn buat_kunci(lat: f64, lon: f64, radius: i64) -> Kunci {
    (format!("{lat:.7},{lon:.7}"), radius)
}

type DataPeta = Arc<(Peta, Vec<Jalan>)>;

#[derive(Default)]
pub struct Mesin {
    pub hasil: Sekali<Kunci, Arc<Hasil>>,
    peta: Sekali<Kunci, DataPeta>,
    tempat: Sekali<Kunci, Arc<Vec<Tempat>>>,
}

impl Mesin {
    pub fn bersihkan(&self) {
        self.hasil.bersihkan();
        self.peta.bersihkan();
        self.tempat.bersihkan();
    }

    /// Tempat usaha sekitar (sekali per lokasi)
    pub fn tempat(&self, lat: f64, lon: f64, maju: Maju) -> Result<Arc<Vec<Tempat>>, String> {
        self.tempat.ambil(buat_kunci(lat, lon, RADIUS_TEMPAT), || {
            Ok(esri::tempat_sekitar(lat, lon, RADIUS_TEMPAT as f64, maju))
        })
    }

    pub fn hitung(
        &self,
        lat: f64,
        lon: f64,
        radius: i64,
        log: Log,
        bilah: &(dyn Fn(f32) + Sync),
    ) -> Result<Arc<Hasil>, String> {
        self.hasil.ambil(buat_kunci(lat, lon, radius), || {
            self.hitung_semua(lat, lon, radius, log, bilah).map(Arc::new)
        })
    }

    fn unduh(&self, lat: f64, lon: f64, r: i64, log: Log) -> Result<DataPeta, String> {
        self.peta.ambil(buat_kunci(lat, lon, r), || {
            std::thread::scope(|s| {
                let here = s.spawn(|| osm::jalan_kemendagri(lat, lon, r));
                let peta = osm::ambil(lat, lon, r, RADIUS_TEMPAT, log)?;
                Ok(Arc::new((peta, here.join().unwrap_or_default())))
            })
        })
    }

    fn hitung_semua(
        &self,
        lat: f64,
        lon: f64,
        radius: i64,
        log: Log,
        bilah: &(dyn Fn(f32) + Sync),
    ) -> Result<Hasil, String> {
        let langkah = AtomicU32::new(0);
        let maju = || {
            let n = langkah.fetch_add(1, Ordering::Relaxed) + 1;
            bilah((20.0 + 80.0 * n as f32 / 120.0).min(99.0));
        };
        // Kalau hasil masih banyak gang, radius pencarian dinaikkan +250 m (maks 2x). Data diambil
        // sekali lagi di radius terbesar lalu disaring, supaya hanya 2x unduh paling banyak.
        let coba = [radius, radius + TAMBAH_RADIUS, radius + 2 * TAMBAH_RADIUS];
        let (mut ambil_r, mut pg_lalu, mut n) = (0, 1.0, 0);
        let mut data: Option<DataPeta> = None;
        let (zona, info, data, r) = loop {
            let r = coba[n];
            if r > ambil_r {
                ambil_r = if n == 0 { radius } else { coba[2] };
                log(format!("Mengambil bangunan & jalan OpenStreetMap (radius {ambil_r} m)..."));
                bilah(5.0);
                let d = self.unduh(lat, lon, ambil_r, log)?;
                let (b, j) = (d.0.bangunan.len(), d.0.jalan.len());
                log(format!("{} bangunan, {j} ruas jalan", fmt(b as i64)));
                bilah(20.0);
                data = Some(d);
            }
            let Some(d) = &data else { return Err("Data peta kosong".into()) };
            let dalam = |b: &&(f64, f64)| geo::dist_m(lat, lon, b.0, b.1) <= r as f64;
            let bangunan: Vec<_> = d.0.bangunan.iter().filter(dalam).copied().collect();
            let (zona, info) = density::hitung(
                lat, lon, &bangunan, &d.0.jalan, &d.1, TAMBAH_HUNIAN_PCT, 75, log, &maju,
            );
            let pg = info.porsi_gang;
            log(format!(
                "  Radius {r} m: {} gang digabung ke jalan induk, kekurangan jalan bernama terbanyak {:.0}%",
                info.ruas_digabung,
                pg * 100.0
            ));
            // sudah cukup, sudah maksimal, atau memperluas radius tidak membantu
            if pg <= BATAS_GANG || n == 2 || (n > 0 && pg > pg_lalu - 0.05) {
                break (zona, info, d.clone(), r);
            }
            pg_lalu = pg;
            n += 1;
            log(format!("  Jalan bernama masih kurang -> radius pencarian dinaikkan ke {} m", coba[n]));
        };
        log("Mencari tempat usaha sekitar...".into());
        let tempat = self.tempat(lat, lon, &maju)?;
        let faktor = faktor::kelompokkan(tempat.iter().chain(&data.0.poi), RADIUS_TEMPAT as f64);
        Ok(Hasil { zona, bangunan: info.bangunan, info, faktor, radius: r })
    }
}
