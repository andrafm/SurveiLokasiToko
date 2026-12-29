//! Jendela utama: keadaan aplikasi dan semua tindakannya (port kelas App di app.py).
mod jendela;
mod lukis;
mod pilih;
mod tampilan;
mod tema;
#[cfg(test)]
mod uji_layar;
mod windows;

use egui_winit::winit::window::Window;
use pilih::Pilih;
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use survei::density::{bulat, Zona};
use survei::esri::{serentak, teks};
use survei::faktor;
use survei::lokasi::{self, Analisa};
use survei::net::{self, kunci};
use survei::penduduk::{self, py_teks};
use survei::proses::{buat_kunci, Hasil, Keadaan, Kunci, Mesin};
use survei::pycompat::{py_float, py_strip, py_title};
use survei::salin::{self, fmt};
use survei::{geo, wilayah, APP, PEMBUAT, VERSI};

const PEMBAGI_MARKET_SHARE: f64 = 39.44;
const RADIUS: [(&str, i64); 3] = [("1 KM", 1000), ("1,5 KM", 1500), ("2 KM", 2000)];
const AKSES: [(&str, i64); 2] = [("MUDAH", 75), ("SULIT", 50)];
const JALUR: [&str; 3] = ["Berangkat", "Pulang", "Hilir Mudik"];
const SEPARATOR: [&str; 3] = ["Ada + U-Turn", "Tidak ada U-Turn", "Tidak ada"];
const TYPE_PERUMAHAN: [&str; 4] = ["Komersil", "Perumnas", "Subsidi", "Pemukiman"];
const KELAS_JALAN: [&str; 3] = ["Jalan Utama", "Sub Jalan Utama", "Jalan Alternatif"];
/// ukuran awal = ukuran minimum jendela
const UKURAN: (f32, f32) = (1480.0, 1000.0);
const PETA_URL: &str =
    "https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Base/MapServer/export";
const TANPA_KOORDINAT: &str = "Tempel link Google Maps atau isi koordinat dulu.";

/// "4.250" / "1,5" / "300 motor" -> angka bulat; bukan angka -> 0
fn angka(s: &str) -> i64 {
    let s = s.replace('.', "").replace(',', ".");
    let n = s.split_whitespace().next().and_then(|x| x.parse::<f64>().ok());
    n.filter(|x| x.is_finite()).map_or(0, |x| x as i64)
}

type Tugas = Box<dyn FnOnce(&mut App) + Send>;

/// Jalur dari thread latar ke jendela
#[derive(Clone)]
struct Kabar {
    kirim: mpsc::Sender<Tugas>,
    ctx: egui::Context,
}
impl Kabar {
    fn tugas(&self, f: impl FnOnce(&mut App) + Send + 'static) {
        // gagal hanya kalau jendela sudah ditutup
        let _ = self.kirim.send(Box::new(f));
        self.ctx.request_repaint();
    }
    fn log(&self, s: String) {
        self.tugas(move |a| a.log(s));
    }
    fn maju(&self, n: f32) {
        self.tugas(move |a| a.kemajuan = n);
    }
}

enum Dialog {
    Tentang,
    Pesan(String),
    Faktor(&'static str, String),
    Ekspor(PathBuf),
}

struct Edit {
    zona: usize,
    baris: usize,
    /// kolom nama (true) atau hunian
    nama: bool,
    isi: String,
    baru: bool,
}

/// (lat, lon) x 1e6, radius, lebar, tinggi
type KunciPeta = (i64, i64, i64, u32, u32);

pub struct App {
    mesin: Arc<Mesin>,
    kabar: Kabar,
    terima: mpsc::Receiver<Tugas>,
    /// hasil yang log & progresnya sedang ditampilkan
    tampil: Arc<Mutex<HashSet<Kunci>>>,

    tab: usize,
    sibuk: bool,
    memproses: bool,
    dialog: Option<Dialog>,
    minta_ekspor: bool,
    fokus_koor: bool,
    catatan: Vec<String>,
    status: String,
    kemajuan: f32,
    log_tampil: bool,

    masukan: String,
    titik: Option<(f64, f64)>,
    alamat: String,
    wil: [Pilih; 4],
    traffic: String,
    speed: String,
    jalur: &'static str,
    separator: &'static str,
    info_jalan: String,
    density: String,
    tipe: &'static str,
    alasan_type: String,
    penduduk: Option<Value>,
    kelas: &'static str,
    info_kelas: String,
    radius: usize,
    satuan: bool,
    analisa: Option<Analisa>,

    zona: Option<[Zona; 4]>,
    akses: [usize; 4],
    faktor: faktor::Hasil,
    radius_pakai: i64,
    sumber: Vec<String>,
    edit: Option<Edit>,
    pilihan: [BTreeSet<usize>; 4],
    /// (zona, kolom hunian?) yang terakhir diklik; dipakai Ctrl+C
    klik_akhir: Option<(usize, bool)>,

    ikon: [egui::TextureHandle; 2],
    peta: Vec<(KunciPeta, egui::TextureHandle)>,
    peta_diminta: HashSet<KunciPeta>,
    peta_ukuran: (KunciPeta, f64),
}

fn gambar(ctx: &egui::Context, nama: &str, png: &[u8]) -> Result<egui::TextureHandle, String> {
    let g = image::load_from_memory(png).map_err(|e| e.to_string())?.into_rgba8();
    let ukuran = [g.width() as usize, g.height() as usize];
    let g = egui::ColorImage::from_rgba_unmultiplied(ukuran, &g);
    Ok(ctx.load_texture(nama, g, egui::TextureOptions::LINEAR))
}

const IKON: &[u8] = include_bytes!("../../../assets/ikon.png");

impl App {
    pub fn baru(ctx: &egui::Context) -> Result<App, String> {
        tema::terapkan(ctx)?;
        let (kirim, terima) = mpsc::channel();
        let ikon = [
            gambar(ctx, "ikon", include_bytes!("../../../assets/ikon_32.png"))?,
            gambar(ctx, "ikon_besar", IKON)?,
        ];
        let mut a = App {
            mesin: Arc::default(),
            kabar: Kabar { kirim, ctx: ctx.clone() },
            terima,
            tampil: Arc::default(),
            tab: 0,
            sibuk: false,
            memproses: false,
            dialog: None,
            minta_ekspor: false,
            fokus_koor: false,
            catatan: vec![],
            status: "Siap.".into(),
            kemajuan: 0.0,
            log_tampil: true,
            masukan: String::new(),
            titik: None,
            alamat: String::new(),
            wil: Default::default(),
            traffic: String::new(),
            speed: String::new(),
            jalur: "",
            separator: "",
            info_jalan: String::new(),
            density: String::new(),
            tipe: "",
            alasan_type: String::new(),
            penduduk: None,
            kelas: "",
            info_kelas: String::new(),
            radius: 0,
            satuan: false,
            analisa: None,
            zona: None,
            akses: [0; 4],
            faktor: faktor::Hasil::new(),
            radius_pakai: 0,
            sumber: vec![],
            edit: None,
            pilihan: Default::default(),
            klik_akhir: None,
            ikon,
            peta: vec![],
            peta_diminta: HashSet::new(),
            peta_ukuran: ((0, 0, 0, 0, 0), 0.0),
        };
        a.kosongkan();
        Ok(a)
    }

    /// Isi awal semua isian & hasil
    fn kosongkan(&mut self) {
        self.masukan.clear();
        self.titik = None;
        self.alamat.clear();
        for w in &mut self.wil[1..] {
            w.isi(vec![]);
        }
        self.wil[0].kosong();
        self.traffic.clear();
        self.speed.clear();
        self.jalur = "Hilir Mudik";
        self.separator = "Tidak ada";
        self.info_jalan = "Klik 'Ambil Koordinat dan Deteksi Wilayah' untuk mengisi otomatis.".into();
        self.density.clear();
        self.tipe = "-";
        self.alasan_type = "-".into();
        self.penduduk = None;
        self.kelas = "-";
        self.info_kelas.clear();
        self.radius = 0;
        self.analisa = None;
        self.zona = None;
        self.akses = [0; 4];
        self.faktor = faktor::Hasil::new();
        self.sumber.clear();
        self.edit = None;
        self.pilihan = Default::default();
        self.klik_akhir = None;
        self.kemajuan = 0.0;
    }

    pub fn mulai(&mut self) {
        self.latar("Memuat daftar provinsi", wilayah::provinsi, |a, d| a.wil[0].isi(d));
    }

    fn lokasi_baru(&mut self) {
        if self.sibuk {
            return;
        }
        self.mesin.bersihkan(); // buang hasil lokasi lama yang sudah selesai (hemat memori)
        kunci(&self.tampil).clear();
        self.kosongkan();
        self.tab = 0;
        self.fokus_koor = true;
        self.log("— Refresh: siap untuk lokasi baru —");
    }

    // ------------------------------------------------------------ util
    fn log(&mut self, s: impl Into<String>) {
        self.status = s.into();
        let t = net::sekarang();
        self.catatan.push(format!("{:02}:{:02}:{:02}  {}", t.jam, t.menit, t.detik, self.status));
        if self.catatan.len() > 500 {
            self.catatan.remove(0);
        }
    }

    fn gagal(&mut self, pesan: &str, galat: &str) {
        self.log(format!("GAGAL - {pesan}: {galat}"));
    }

    /// Kerjakan `f` di thread lain, lalu `selesai` di jendela
    fn latar<T: Send + 'static>(
        &mut self,
        pesan: &'static str,
        f: impl FnOnce() -> Result<T, String> + Send + 'static,
        selesai: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.log(format!("{pesan}..."));
        let k = self.kabar.clone();
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
                .unwrap_or(Err("Kesalahan di dalam aplikasi".into()));
            k.tugas(move |a| match r {
                Ok(v) => selesai(a, v),
                Err(e) => {
                    a.gagal(pesan, &e);
                    if matches!(pesan, "PROSES" | "ANALISA") {
                        a.selesai();
                        a.dialog = Some(Dialog::Pesan(format!("Gagal:\n{e}")));
                    }
                }
            });
        });
    }

    fn selesai(&mut self) {
        (self.sibuk, self.memproses) = (false, false);
    }

    fn salin(&mut self, isi: String, apa: &str) {
        self.kabar.ctx.copy_text(isi);
        self.log(format!("Tersalin: {apa}. Tempel (Ctrl+V) di Excel."));
    }

    // ------------------------------------------------------------ wilayah manual
    fn pilih_wilayah(&mut self, tingkat: usize) {
        for w in &mut self.wil[tingkat + 1..] {
            w.isi(vec![]);
        }
        let Some(kode) = self.wil[tingkat].kode.clone() else { return };
        type Muat = fn(&str) -> Result<wilayah::Daftar, String>;
        let (pesan, muat): (_, Muat) = match tingkat {
            0 => ("Memuat kota/kabupaten", wilayah::kabupaten),
            1 => ("Memuat kecamatan", wilayah::kecamatan),
            2 => ("Memuat kelurahan/desa", wilayah::kelurahan),
            _ => return,
        };
        let k = kode.clone();
        self.latar(pesan, move || muat(&k).map(|d| (k, d)), move |a, (k, d)| {
            if a.wil[tingkat].kode.as_ref() == Some(&k) {
                a.wil[tingkat + 1].isi(d); // pilihan belum diganti selagi menunggu
            }
        });
        if let (2, Some(no)) = (tingkat, wilayah::kode_dukcapil(&kode)) {
            self.latar("Mengambil data penduduk terbaru", move || penduduk::kecamatan(no), move |a, p| {
                if a.wil[2].kode.as_ref() == Some(&kode) {
                    a.density = fmt(p["jumlah_penduduk"].as_i64().unwrap_or(0));
                    a.penduduk = Some(p);
                }
            });
        }
    }

    fn market_share(&self) -> i64 {
        bulat(angka(&self.density) as f64 / PEMBAGI_MARKET_SHARE)
    }

    fn info_penduduk(&self) -> String {
        let mut s = String::new();
        if let Some(p) = &self.penduduk {
            let luas = &p["luas_km2"];
            let ada = !luas.is_null() && luas.as_f64() != Some(0.0) && luas.as_str() != Some("");
            let luas = if ada { format!(", luas {} km²", py_teks(luas)) } else { String::new() };
            s = format!("Sumber penduduk: {}{luas}, diambil {}\n", teks(p, "sumber"), teks(p, "diambil"));
        }
        s + "Type perumahan: " + &self.alasan_type
    }

    // ------------------------------------------------------------ ambil koordinat + analisa
    fn ambil_dan_deteksi(&mut self, lanjut: bool) {
        if self.sibuk {
            return;
        }
        let isi = py_strip(&self.masukan).to_string();
        if isi.is_empty() {
            self.dialog = Some(Dialog::Pesan(TANPA_KOORDINAT.into()));
            return;
        }
        self.sibuk = true;
        let k = self.kabar.clone();
        let kerja = move || {
            k.log("Membaca koordinat...".into());
            k.maju(5.0);
            let (lat, lon) = geo::resolve_input(&isi)?;
            k.log(format!("Koordinat: {lat:.7}, {lon:.7}"));
            k.maju(15.0);
            k.tugas(move |a| a.panaskan((lat, lon))); // density & faktor mulai dihitung di latar belakang
            let a = lokasi::analisa(lat, lon, &|s| k.log(s))?;
            let kec = &a.wilayah.kode_kec;
            let d = serentak(4, 4, |i| match i {
                0 => wilayah::provinsi(),
                1 => wilayah::kabupaten(&kec[..2]),
                2 => wilayah::kecamatan(&kec[..5]),
                _ => wilayah::kelurahan(kec),
            });
            Ok((a, d.into_iter().collect::<Result<Vec<_>, String>>()?))
        };
        self.latar("ANALISA", kerja, move |a, (h, d)| {
            a.isi_analisa(h, d);
            if lanjut {
                a.proses();
            }
        });
    }

    fn isi_analisa(&mut self, a: Analisa, daftar: Vec<wilayah::Daftar>) {
        let w = &a.wilayah;
        let (lat, lon) = (a.lat, a.lon);
        self.titik = Some((lat, lon));
        self.alamat = a.alamat.clone();
        for (p, d) in self.wil.iter_mut().zip(daftar) {
            p.isi(d);
        }
        self.wil[0].pilih_kode(&w.kode_kec[..2]);
        self.wil[1].pilih_kode(&w.kode_kec[..5]);
        self.wil[2].pilih_kode(&w.kode_kec);
        if !self.wil[3].pilih_kode(&w.kode_kel) {
            self.wil[3].pilih_nama(&w.kel);
        }
        let j = &a.jalan;
        self.traffic = j.traffic.to_string();
        self.speed = j.speed.to_string();
        (self.jalur, self.separator, self.kelas) = (j.jalur, j.separator, j.kelas);
        let nama = |kosong: &'static str| if j.nama.is_empty() { kosong.to_string() } else { j.nama.clone() };
        self.info_kelas = format!("otomatis · {}", nama("jalan depan toko"));
        self.info_jalan = format!(
            "Jalan depan toko: {} · {} · {} · {}.\nTraffic & Speed = ESTIMASI dari kelas jalan, lajur, kepadatan \
             penduduk & jaringan jalan sekitar. Ganti dengan hitungan lapangan bila ada.",
            nama("-"), j.kelas, j.alasan, j.sumber
        );
        self.density = fmt(a.penduduk["jumlah_penduduk"].as_i64().unwrap_or(0));
        self.penduduk = Some(a.penduduk.clone());
        (self.tipe, self.alasan_type) = (a.type_perumahan, a.alasan_type.clone());
        self.kemajuan = 100.0;
        self.log(format!("Lokasi: {}, Kec. {}, {} · siap PROSES", w.kel, w.kec, w.kab));
        self.analisa = Some(a);
        self.selesai();
        self.panaskan((lat, lon)); // kalau yang di latar belakang gagal / radius diganti
    }

    fn buka_maps(&mut self) {
        let url = match self.titik {
            Some((a, b)) => format!(
                "https://www.google.com/maps/search/?api=1&query={},{}",
                py_float(a),
                py_float(b)
            ),
            None => py_strip(&self.masukan).to_string(),
        };
        if url.starts_with("http://") || url.starts_with("https://") {
            if let Err(e) = windows::buka(&url) {
                self.gagal("Buka Maps", &e);
            }
        }
    }

    // ------------------------------------------------------------ proses
    fn radius_m(&self) -> i64 {
        RADIUS[self.radius].1
    }

    /// Hitung density + faktor. Log & progres hanya tampil bila PROSES sedang menunggu hasil ini.
    fn penghitung(&self, (lat, lon): (f64, f64)) -> impl FnOnce() -> Result<Arc<Hasil>, String> + Send {
        let (m, k, tampil, r) = (self.mesin.clone(), self.kabar.clone(), self.tampil.clone(), self.radius_m());
        let id = buat_kunci(lat, lon, r);
        move || {
            let lihat = || kunci(&tampil).contains(&id);
            let log = |s| if lihat() { k.log(s) };
            m.hitung(lat, lon, r, &log, &|n| if lihat() { k.maju(n) })
        }
    }

    /// Mulai menghitung di latar belakang (tanpa log), supaya saat PROSES diklik hasilnya hampir siap
    fn panaskan(&mut self, (lat, lon): (f64, f64)) {
        if self.mesin.hasil.keadaan(&buat_kunci(lat, lon, self.radius_m())) != Keadaan::Belum {
            return;
        }
        let f = self.penghitung((lat, lon));
        std::thread::spawn(f); // kalau gagal, PROSES mencoba lagi dan menampilkan kesalahannya
        let m = self.mesin.clone();
        std::thread::spawn(move || m.tempat(lat, lon, &|| {})); // tidak tergantung radius
    }

    fn proses(&mut self) {
        if self.sibuk {
            return;
        }
        let (Some(titik), true) = (self.titik, self.analisa.is_some()) else {
            self.ambil_dan_deteksi(true);
            return;
        };
        (self.sibuk, self.memproses, self.kemajuan) = (true, true, 0.0);
        let id = buat_kunci(titik.0, titik.1, self.radius_m());
        kunci(&self.tampil).insert(id.clone());
        let f = self.penghitung(titik);
        let keadaan = self.mesin.hasil.keadaan(&id);
        self.latar("PROSES", f, |a, h| a.isi_hasil(&h));
        match keadaan {
            Keadaan::Selesai => self.log("Hasil sudah dihitung di latar belakang."),
            Keadaan::Jalan => self.log("Melanjutkan proses yang sudah berjalan di latar belakang..."),
            Keadaan::Belum => {}
        }
    }

    fn isi_hasil(&mut self, h: &Hasil) {
        self.radius_pakai = h.radius;
        self.zona = Some(h.zona.clone());
        self.faktor = h.faktor.clone();
        self.edit = None;
        self.pilihan = Default::default();
        if let Some(k) = KELAS_JALAN.iter().find(|k| **k == h.info.kelas_jalan_saran) {
            if !KELAS_JALAN.contains(&self.kelas) {
                self.kelas = k;
                self.info_kelas = "otomatis · peta OSM".into();
            }
        }
        let luas = if h.radius > self.radius_m() {
            format!(", pencarian nama jalan diperluas ke {} m", h.radius)
        } else {
            String::new()
        };
        let t = net::sekarang();
        self.sumber = vec![
            self.info_penduduk().split('\n').next().unwrap_or("").into(),
            format!(
                "Bangunan & jalan: OpenStreetMap ({} bangunan, radius {}{luas})",
                fmt(h.bangunan as i64),
                RADIUS[self.radius].0
            ),
            "Nama jalan: OSM, Kemendagri (HERE) & Esri; gang tanpa nama diberi nomor".into(),
            "Tempat usaha: Esri World Geocoding + OpenStreetMap".into(),
            format!(
                "Dibuat: {:02}-{:02}-{} {:02}:{:02} dengan {APP} v{VERSI} — {PEMBUAT}",
                t.hari, t.bulan, t.tahun, t.jam, t.menit
            ),
        ];
        self.hitung_market();
        self.kemajuan = 100.0;
        self.log("SELESAI. Lihat tab Density dan Faktor Pendukung.");
        self.selesai();
        self.tab = 1;
    }

    // ------------------------------------------------------------ density
    fn hitung_market(&mut self) {
        for (z, a) in self.zona.iter_mut().flatten().zip(self.akses) {
            z.density = z.rows.iter().map(|r| r.1).sum();
            z.market = bulat((z.density * AKSES[a].1) as f64 / 100.0);
        }
    }

    fn total_market(&self) -> Option<i64> {
        Some(self.zona.as_ref()?.iter().map(|z| z.market).sum())
    }

    fn simpan_edit(&mut self) {
        let (Some(e), Some(zona)) = (self.edit.take(), &mut self.zona) else { return };
        let rows = &mut zona[e.zona].rows;
        let mut b = rows.get(e.baris).cloned().unwrap_or_default();
        if e.nama {
            b.0 = py_strip(&e.isi).into();
        } else {
            b.1 = angka(&e.isi);
        }
        match rows.get_mut(e.baris) {
            Some(r) => *r = b,
            None => rows.push(b),
        }
        rows.retain(|r| !r.0.is_empty() || r.1 != 0);
        self.pilihan[e.zona].clear();
        self.hitung_market();
    }

    fn salin_kolom(&mut self, z: usize, unit: bool, baris: Option<Vec<usize>>) {
        let Some(zona) = &self.zona else {
            self.belum_proses();
            return;
        };
        let rows = &zona[z].rows;
        let nama = py_title(geo::ZONA[z]);
        let (nomor, apa) = match baris {
            Some(b) => (b.clone(), format!("{} sel Zona {nama}", b.len())),
            None => {
                let k = if unit { "jumlah hunian" } else { "nama jalan" };
                ((0..rows.len()).collect(), format!("Zona {nama} - {k} ({} baris)", rows.len()))
            }
        };
        let isi = nomor.iter().filter_map(|&i| rows.get(i)).map(|r| match unit {
            true => salin::nilai(r.1, "Unit", self.satuan),
            false => r.0.clone(),
        });
        let isi = isi.collect::<Vec<_>>().join("\n");
        self.salin(isi, &apa);
    }

    // ------------------------------------------------------------ salin / ekspor
    fn belum_proses(&mut self) {
        self.dialog = Some(Dialog::Pesan("Jalankan PROSES dulu di tab 1.".into()));
    }

    fn data_titik(&self) -> salin::Titik {
        let w = |i: usize| self.wil[i].teks.clone();
        let t = |s: &str| py_strip(s).to_string();
        salin::Titik {
            alamat: t(&self.alamat),
            koordinat: self.teks_koordinat().unwrap_or_default(),
            prov: w(0),
            kab: w(1),
            kec: w(2),
            kel: w(3),
            radius: RADIUS[self.radius].0.into(),
            traffic: t(&self.traffic),
            speed: t(&self.speed),
            jalur: self.jalur.into(),
            separator: self.separator.into(),
            density_kec: angka(&self.density),
            market_share: self.market_share(),
            type_perumahan: self.tipe.into(),
        }
    }

    fn teks_koordinat(&self) -> Option<String> {
        self.titik.map(|(a, b)| format!("{a:.7}, {b:.7}"))
    }

    fn teks_akses(&self) -> [&'static str; 4] {
        self.akses.map(|a| AKSES[a].0)
    }

    fn salin_titik(&mut self) {
        self.salin(salin::tsv(&salin::baris_titik(&self.data_titik(), self.satuan)), "Titik Lokasi & Kriteria");
    }

    fn salin_ringkas(&mut self) {
        match &self.zona {
            Some(z) => {
                let b = salin::baris_ringkas_zona(z, &self.teks_akses(), self.satuan);
                self.salin(salin::tsv(&b), "Ringkasan density");
            }
            None => self.belum_proses(),
        }
    }

    fn salin_faktor(&mut self) {
        let b = salin::baris_faktor(&self.faktor, self.kelas, self.satuan);
        self.salin(salin::tsv(&b), "Faktor Pendukung");
    }

    fn ekspor(&mut self, induk: Option<&Window>) {
        if self.zona.is_none() {
            self.belum_proses();
            return;
        }
        let kec = Some(&self.wil[2].teks).filter(|t| !t.is_empty());
        let kec: String = kec
            .map_or("lokasi", |t| t)
            .chars()
            .filter(|c| c.is_alphanumeric() || " -_".contains(*c))
            .collect();
        let t = net::sekarang();
        let nama = format!(
            "Survei_{}_{:04}{:02}{:02}_{:02}{:02}.xlsx",
            kec.trim(), t.tahun, t.bulan, t.hari, t.jam, t.menit
        );
        let awal = net::baca_pengaturan("folder_ekspor").map(PathBuf::from).filter(|p| p.is_dir());
        let dok = || Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join("Documents"));
        let mut d = rfd::FileDialog::new()
            .set_title("Simpan Excel")
            .set_file_name(nama)
            .add_filter("Excel", &["xlsx"]);
        if let Some(p) = awal.or_else(|| dok().filter(|p| p.is_dir())) {
            d = d.set_directory(p);
        }
        if let Some(f) = induk {
            d = d.set_parent(f);
        }
        if let Some(p) = d.save_file() {
            self.simpan_excel(p);
        }
    }

    fn simpan_excel(&mut self, mut path: PathBuf) {
        let Some(zona) = &self.zona else { return };
        if path.extension().is_none() {
            path.set_extension("xlsx");
        }
        let isi = salin::ekspor_excel(
            &self.data_titik(), zona, &self.teks_akses(), &self.faktor, self.kelas, &self.sumber,
        );
        if let Err(e) = std::fs::write(&path, isi) {
            // 5 = ditolak, 32/33 = sedang dipakai program lain
            self.dialog = Some(Dialog::Pesan(match e.raw_os_error() {
                Some(5 | 32 | 33) => "File Excel sedang terbuka atau folder tidak bisa ditulisi.\n\
                                      Tutup filenya / pilih folder lain lalu coba lagi."
                    .into(),
                _ => format!("Gagal menyimpan Excel:\n{e}"),
            }));
            return;
        }
        if let Some(f) = path.parent() {
            net::simpan_pengaturan("folder_ekspor", &f.to_string_lossy());
        }
        self.log(format!("Excel tersimpan: {}", path.display()));
        self.dialog = Some(Dialog::Ekspor(path));
    }

    fn buka_ekspor(&mut self, path: &Path, folder: bool) {
        let p = path.to_string_lossy();
        let r = if folder { windows::tampilkan(&p) } else { windows::buka(&p) };
        self.dialog = r.err().map(|e| Dialog::Pesan(format!("Tidak bisa membuka file:\n{e}")));
    }

    // ------------------------------------------------------------ peta
    /// Satu gambar peta dari layanan Esri World Dark Gray, pas seukuran bidang gambar
    fn ambil_peta(&mut self, id: KunciPeta, res: f64) {
        let Some((lat, lon)) = self.titik else { return };
        if !self.peta_diminta.insert(id) {
            return;
        }
        let (w, h) = (f64::from(id.3), f64::from(id.4));
        let mx = lon * 20037508.34 / 180.0;
        let my = (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0).tan().ln() * 6378137.0;
        let (dx, dy) = (w / 2.0 * res, h / 2.0 * res);
        let bbox = [mx - dx, my - dy, mx + dx, my + dy].map(py_float).join(",");
        let url = format!(
            "{PETA_URL}?bbox={}&bboxSR=3857&imageSR=3857&size={},{}&format=png&f=image",
            net::quote_plus(&bbox),
            id.3,
            id.4
        );
        let k = self.kabar.clone();
        std::thread::spawn(move || {
            let g = net::ambil_bytes(&url, 20).and_then(|b| gambar(&k.ctx, "peta", &b));
            k.tugas(move |a| {
                a.peta_diminta.remove(&id);
                if let Ok(g) = g {
                    if a.peta.len() >= 6 {
                        drop(a.peta.remove(0)); // simpan beberapa gambar terakhir saja
                    }
                    a.peta.push((id, g));
                }
            });
        });
    }

    /// Satu bingkai layar
    pub fn bingkai(&mut self, ui: &mut egui::Ui, induk: Option<&Window>) {
        while let Ok(t) = self.terima.try_recv() {
            t(self);
        }
        self.gambar(ui);
        if std::mem::take(&mut self.minta_ekspor) {
            self.ekspor(induk);
        }
    }
}

pub use jendela::buka;
