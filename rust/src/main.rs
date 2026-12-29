//! Survei Lokasi Toko: jendela aplikasi.
//!
//! `SurveiLokasiToko.exe --uji "<koordinat / link>" [radius meter]` = proses tanpa jendela, cetak JSON.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod gui;

use survei::{esri, geo, lokasi, net, proses::Mesin, APP};

fn uji(teks: &str, radius: i64) -> Result<String, String> {
    let t = std::time::Instant::now();
    let detik = || (t.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let log = |s: String| eprintln!("{:6.1}  {s}", t.elapsed().as_secs_f32());
    let (lat, lon) = geo::resolve_input(teks)?;
    let a = lokasi::analisa(lat, lon, &log)?;
    let analisa = detik();
    let m = Mesin::default();
    // sama seperti jendela: tempat usaha dicari bersamaan dengan density
    let r = std::thread::scope(|s| {
        s.spawn(|| m.tempat(lat, lon, &|| {}));
        m.hitung(lat, lon, radius, &log, &|_| {})
    })?;
    let zona: Vec<_> = (0..4).map(|i| (geo::ZONA[i], r.zona[i].density, &r.zona[i].rows)).collect();
    let j = serde_json::json!({"alamat": a.alamat, "detik_analisa": analisa, "detik_total": detik(),
        "zona": zona, "faktor": r.faktor, "pencarian": esri::JUMLAH_CARI, "dibuat": net::sekarang().tanggal_iso()});
    serde_json::to_string_pretty(&j).map_err(|e| e.to_string())
}

fn jalan() -> Result<(), String> {
    let arg: Vec<String> = std::env::args().collect();
    if arg.get(1).is_some_and(|a| a == "--uji") {
        let teks = arg.get(2).ok_or("pakai: --uji <koordinat> [radius]")?;
        let radius = arg.get(3).and_then(|r| r.parse().ok()).unwrap_or(1000);
        println!("{}", uji(teks, radius)?);
        return Ok(());
    }
    gui::buka()
}

fn main() {
    if let Err(e) = jalan() {
        eprintln!("{e}");
        let d = rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error);
        d.set_title(APP).set_description(e).show();
        std::process::exit(1);
    }
}
