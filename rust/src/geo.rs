//! Koordinat: baca dari teks / link Google Maps, jarak, arah, dan zona (port core/geo.py).
use crate::net;
use crate::pycompat::{py_strip, Re};
use std::sync::LazyLock;

const NUM: &str = r"(-?\d{1,3}\.\d+)";
pub const ZONA: [&str; 4] = ["BARAT", "SELATAN", "UTARA", "TIMUR"]; // urutan sesuai template

static TEMPAT: LazyLock<Re> = LazyLock::new(|| Re::new(&format!("!3d{NUM}!4d{NUM}")));
static POLA: LazyLock<[Re; 3]> = LazyLock::new(|| {
    [
        Re::new(&format!(r"[?&](?:q|query|ll|destination|center)={NUM},\s*{NUM}")),
        Re::new(&format!(r"@{NUM},\s*{NUM}")),
        Re::new(&format!(r"(?<![\d.]){NUM}\s*,\s*{NUM}")),
    ]
});
static DMS: LazyLock<Re> = LazyLock::new(|| {
    Re::new(
        r#"(\d+)°\s*(\d+)'\s*([\d.]+)"?\s*([NS])\s+(\d+)°\s*(\d+)'\s*([\d.]+)"?\s*([EW])"#,
    )
});
static LANJUT: LazyLock<Re> = LazyLock::new(|| Re::new(r#"continue=([^&"]+)"#));

/// `urllib.parse.unquote`
pub fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = |k: usize| b.get(k).and_then(|c| (*c as char).to_digit(16));
        if let (b'%', Some(a), Some(c)) = (b[i], hex(i + 1), hex(i + 2)) {
            o.push((a * 16 + c) as u8);
            i += 3;
        } else {
            o.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&o).into_owned()
}

/// Cari koordinat di teks atau URL.
pub fn parse_coords(teks: &str) -> Option<(f64, f64)> {
    let t = unquote(teks);
    let dua = |r: &Re| {
        let c = r.captures(&t)?;
        Some((c[1].parse::<f64>().ok()?, c[2].parse::<f64>().ok()?))
    };
    if let Some(p) = dua(&TEMPAT) {
        return Some(p); // titik tempat yang dipilih di URL Google Maps (paling akurat)
    }
    for r in POLA.iter() {
        if let Some((a, b)) = dua(r) {
            if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) {
                return Some((a, b));
            }
        }
    }
    let c = DMS.captures(&t)?;
    let f = |i: usize| c[i].parse::<f64>().ok();
    let v = |i: usize| -> Option<f64> {
        let x = f(i)? + f(i + 1)? / 60.0 + f(i + 2)? / 3600.0;
        Some(if matches!(&c[i + 3], "S" | "W") { -x } else { x })
    };
    Some((v(1)?, v(5)?))
}

/// Teks bisa berupa 'lat, lon' atau link Google Maps (termasuk maps.app.goo.gl).
pub fn resolve_input(teks: &str) -> Result<(f64, f64), String> {
    let teks = py_strip(teks);
    if let Some(c) = parse_coords(teks) {
        return Ok(c);
    }
    if teks.starts_with("http") {
        let (isi, akhir) = net::get(teks, &[], 20, 1)?;
        let awal: String = isi.chars().take(200_000).collect();
        for calon in [akhir.as_str(), awal.as_str()] {
            if let Some(c) = parse_coords(calon) {
                return Ok(c);
            }
            // halaman persetujuan cookie
            if let Some(c) = LANJUT.captures(calon).and_then(|m| parse_coords(&unquote(&m[1]))) {
                return Ok(c);
            }
        }
    }
    Err("Koordinat tidak ditemukan. Isi format '-8.2765, 113.3725' atau tempel link Google Maps.".into())
}

/// Proyeksi sederhana ke meter di sekitar titik pusat (akurat untuk radius beberapa km).
pub struct LocalProj {
    lat0: f64,
    lon0: f64,
    pub kx: f64,
    pub ky: f64,
}
impl LocalProj {
    pub fn new(lat0: f64, lon0: f64) -> Self {
        LocalProj { lat0, lon0, kx: 111320.0 * lat0.to_radians().cos(), ky: 110540.0 }
    }
    pub fn xy(&self, (lat, lon): (f64, f64)) -> (f64, f64) {
        ((lon - self.lon0) * self.kx, (lat - self.lat0) * self.ky)
    }
}

pub fn dist_m(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let (dp, dl) = (p2 - p1, (lon2 - lon1).to_radians());
    let (a, b) = ((dp / 2.0).sin(), (dl / 2.0).sin());
    2.0 * 6371000.0 * (a * a + p1.cos() * p2.cos() * (b * b)).sqrt().asin()
}

/// Indeks zona di `ZONA`: Utara 315-45°, Timur 45-135°, Selatan 135-225°, Barat 225-315°.
pub fn zona_dari_xy(x: f64, y: f64) -> usize {
    let b = (x.atan2(y).to_degrees() + 360.0) % 360.0;
    if !(45.0..315.0).contains(&b) {
        2
    } else if b < 135.0 {
        3
    } else if b < 225.0 {
        1
    } else {
        0
    }
}

pub fn bbox(lat: f64, lon: f64, r: f64) -> [f64; 4] {
    let dlat = r / 110540.0;
    let dlon = r / (111320.0 * lat.to_radians().cos());
    [lon - dlon, lat - dlat, lon + dlon, lat + dlat]
}

#[cfg(test)]
mod tes {
    use super::*;
    #[test]
    fn bentuk_koordinat() {
        let a = Some((-8.2765, 113.3725));
        for t in [
            "-8.2765, 113.3725",
            "https://www.google.com/maps/place/X/@-1.5,2.5,17z/data=!3m1!3d-8.2765!4d113.3725",
            "https://www.google.com/maps?q=-8.2765%2C113.3725",
            "https://www.google.com/maps/@-8.2765,113.3725,15z",
        ] {
            assert_eq!(parse_coords(t), a, "{t}");
        }
        assert_eq!(parse_coords("7°30'0.0\"S 112°15'0.0\"E"), Some((-7.5, 112.25)));
        assert_eq!(parse_coords("Jl. Raya No 12, 34"), None);
    }
}
