//! Survei Lokasi Toko: logika, jaringan, dan data (port core/ Python).

/// Regex Python (`re`) yang disusun sekali; `re!` peka huruf besar, `re_i!` tidak.
#[macro_export]
macro_rules! re {
    ($p:expr) => {{
        static R: std::sync::LazyLock<$crate::pycompat::Re> =
            std::sync::LazyLock::new(|| $crate::pycompat::Re::new($p));
        &*R
    }};
}
#[macro_export]
macro_rules! re_i {
    ($p:expr) => {{
        static R: std::sync::LazyLock<$crate::pycompat::Re> =
            std::sync::LazyLock::new(|| $crate::pycompat::Re::new_i($p));
        &*R
    }};
}

pub mod density;
pub mod esri;
pub mod faktor;
pub mod geo;
pub mod lokasi;
pub mod net;
pub mod osm;
pub mod penduduk;
#[rustfmt::skip]
mod pola_faktor;
pub mod proses;
pub mod pycompat;
pub mod salin;
pub mod wilayah;
pub mod xlsx;

pub const APP: &str = "Survei Lokasi Toko";
pub const VERSI: &str = "2.0";
pub const PEMBUAT: &str = "AndraFM";
pub const TAHUN: u32 = 2026;

pub type Log<'a> = &'a (dyn Fn(String) + Sync);
pub type Maju<'a> = &'a (dyn Fn() + Sync);

#[cfg(test)]
mod uji_rekaman;
