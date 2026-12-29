//! Uji layar: jendela digambar sungguhan (tanpa monitor), teksnya dibaca, mouse & papan ketik ditiru.
//! Semua data rekaan, tanpa internet.
use super::*;
use egui::{vec2, Event, Key, Modifiers, PointerButton, Pos2, Rect};

struct Uji {
    ctx: egui::Context,
    app: App,
    waktu: f64,
    salinan: String,
}

fn kumpul(s: &egui::Shape, klip: Rect, out: &mut Vec<(String, Rect)>) {
    match s {
        egui::Shape::Vec(v) => v.iter().for_each(|s| kumpul(s, klip, out)),
        egui::Shape::Text(t) => {
            let r = Rect::from_min_size(t.pos, t.galley.size());
            if r.intersects(klip) {
                out.push((t.galley.text().to_string(), r));
            }
        }
        _ => {}
    }
}

fn zona(n: i64) -> Zona {
    let rows = vec![(format!("Jl. Mawar {n}"), 100 * n), (format!("Gang Melati {n}"), 7)];
    Zona { rows, ..Default::default() }
}

impl Uji {
    fn baru() -> Uji {
        let ctx = egui::Context::default();
        let app = App::baru(&ctx).expect("app");
        Uji { ctx, app, waktu: 0.0, salinan: String::new() }
    }
    fn berisi() -> Uji {
        let mut u = Uji::baru();
        let a = &mut u.app;
        a.zona = Some([1, 2, 3, 4].map(zona));
        a.faktor.insert("spbu", vec!["SPBU Pertamina 54.601.01 Contoh".into()]);
        a.titik = Some((-7.2575, 112.7521));
        a.peta_diminta.clear();
        a.hitung_market();
        u
    }
    fn frame(&mut self, events: Vec<Event>, m: Modifiers) -> Vec<(String, Rect)> {
        self.waktu += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(UKURAN.0, UKURAN.1))),
            time: Some(self.waktu),
            events: std::iter::once(Event::ModifiersChanged(m)).chain(events).collect(),
            focused: true,
            ..Default::default()
        };
        // gambar peta tidak diunduh saat diuji
        self.app.peta_ukuran.1 = self.waktu;
        let app = &mut self.app;
        let mut h = self.ctx.clone().run_ui(input, |ui| app.bingkai(ui, None));
        h.textures_delta.clear();
        for c in h.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = c {
                self.salinan = t;
            }
        }
        let mut teks = vec![];
        h.shapes.iter().for_each(|s| kumpul(&s.shape, s.clip_rect, &mut teks));
        teks
    }
    fn diam(&mut self) -> Vec<(String, Rect)> {
        self.frame(vec![], Modifiers::NONE);
        self.frame(vec![], Modifiers::NONE)
    }
    fn ada(&mut self, teks: &str) -> bool {
        self.diam().iter().any(|t| t.0.contains(teks))
    }
    fn klik_n(&mut self, teks: &str, kali: usize, m: Modifiers) {
        let semua = self.diam();
        let r = semua.iter().rfind(|t| t.0 == teks);
        let pos = r.unwrap_or_else(|| panic!("'{teks}' tidak tergambar: {semua:?}")).1.center();
        self.frame(vec![Event::PointerMoved(pos)], m);
        for pressed in [true, false].repeat(kali) {
            let e = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: m };
            self.frame(vec![e], m);
        }
        self.waktu += 1.0; // klik berikutnya bukan klik ganda
    }
    fn klik(&mut self, teks: &str) {
        self.klik_n(teks, 1, Modifiers::NONE);
    }
    fn tekan(&mut self, key: Key) {
        for pressed in [true, false] {
            let e = Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
            self.frame(vec![e], Modifiers::NONE);
        }
    }
    fn ketik(&mut self, teks: &str) {
        self.frame(vec![Event::Text(teks.into())], Modifiers::NONE);
    }
}

#[test]
fn angka_isian() {
    for (s, n) in [("4.250", 4250), ("1,5", 1), ("300 motor", 300), ("", 0), ("abc", 0), ("-12", -12), ("inf", 0)] {
        assert_eq!(angka(s), n, "{s}");
    }
}

#[test]
fn tiga_tab_tergambar() {
    let mut u = Uji::berisi();
    for t in ["Titik Lokasi", "Kriteria Jalan", "Kriteria Penduduk", "Ringkasan Hasil", "Peta Lokasi & Zona",
              "Radius 1 KM", "Sembunyikan log", "-7.2575000, 112.7521000", "Utara"] {
        assert!(u.ada(t), "{t}");
    }
    u.klik("Density / Kepadatan Penduduk");
    for t in ["Zona Barat", "Jl. Mawar 4", "400 Unit", "tambah jalan", "Export Excel"] {
        assert!(u.ada(t), "{t}");
    }
    u.klik("Faktor / Market Pendukung");
    for t in ["Pusat Otomotif", "ADA", "TIDAK ADA", "1 Toko", "Tidak ada dalam radius pencarian"] {
        assert!(u.ada(t), "{t}");
    }
}

#[test]
fn salin_sel_dan_kolom() {
    let mut u = Uji::berisi();
    u.app.tab = 1;
    u.klik("Jl. Mawar 2");
    u.frame(vec![Event::Copy], Modifiers::NONE);
    assert_eq!(u.salinan, "Jl. Mawar 2");
    u.klik("200 Unit");
    u.klik_n("Gang Melati 2", 1, Modifiers::SHIFT);
    u.frame(vec![Event::Copy], Modifiers::NONE);
    assert_eq!(u.salinan, "Jl. Mawar 2\nGang Melati 2");
    u.klik("Salin unit"); // yang terakhir tergambar = Zona Timur
    assert_eq!(u.salinan, "400\n7");
    u.app.satuan = true;
    u.klik("Salin unit");
    assert_eq!(u.salinan, "400 Unit\n7 Unit");
}

#[test]
fn ubah_dan_tambah_baris() {
    let mut u = Uji::berisi();
    u.app.tab = 1;
    u.klik_n("300 Unit", 2, Modifiers::NONE);
    u.diam();
    u.ketik("1.000"); // isi lama tersorot semua, jadi terganti
    u.tekan(Key::Enter);
    let z = u.app.zona.clone().expect("zona");
    assert_eq!((z[2].rows[0].1, z[2].density, z[2].market), (1000, 1007, 755));
    u.klik_n("tambah jalan", 2, Modifiers::NONE);
    u.diam();
    u.ketik("Jl. Baru");
    u.tekan(Key::Enter);
    assert_eq!(u.app.zona.as_ref().expect("zona")[3].rows[2], ("Jl. Baru".to_string(), 0));
    u.klik_n("Jl. Baru", 2, Modifiers::NONE);
    u.diam();
    u.ketik("batal");
    u.tekan(Key::Escape);
    assert_eq!(u.app.zona.as_ref().expect("zona")[3].rows[2].0, "Jl. Baru");
}

#[test]
fn dialog_faktor() {
    let mut u = Uji::berisi();
    u.app.tab = 2;
    u.klik_n("Gudang", 2, Modifiers::NONE);
    u.diam();
    u.ketik("Gudang A ;\n\n Gudang B");
    u.klik("Simpan");
    assert_eq!(u.app.faktor["gudang"], ["Gudang A", "Gudang B"]);
    assert!(u.app.dialog.is_none());
    u.klik("Salin Faktor Pendukung");
    assert!(u.salinan.contains("b. Gudang\t2\tNama Toko :\tGudang A\tGudang B"), "{}", u.salinan);
}

#[test]
fn pilih_wilayah_dengan_ketik() {
    let mut u = Uji::baru();
    let d = [("35", "Jawa Timur"), ("33", "Jawa Tengah"), ("51", "Bali")];
    u.app.wil[3].isi(d.map(|x| (x.0.to_string(), x.1.to_string())).to_vec());
    let r = u.diam().iter().find(|t| t.0 == "Kelurahan / Desa").expect("label").1;
    let pos = r.left_bottom() + vec2(20.0, 14.0);
    for pressed in [true, false] {
        let e = Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        u.frame(vec![Event::PointerMoved(pos), e], Modifiers::NONE);
    }
    assert!(u.ada("Jawa Tengah"));
    u.ketik("jawa");
    assert!(u.ada("Jawa Tengah") && !u.ada("Bali"));
    u.klik("Jawa Tengah");
    assert_eq!((u.app.wil[3].kode.as_deref(), u.app.wil[3].teks.as_str()), (Some("33"), "Jawa Tengah"));
}

/// Mengetik cepat: huruf tidak boleh hilang, berapa pun kejadian yang masuk dalam satu gambar
#[test]
fn ketik_cepat_tidak_hilang() {
    let koor = "-7.2575, 112.7521";
    let mut kejadian = vec![];
    for c in koor.chars() {
        let key = Key::from_name(&c.to_string()).unwrap_or(Key::Space);
        for pressed in [true, false] {
            kejadian.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            if pressed {
                kejadian.push(Event::Text(c.to_string()));
            }
        }
    }
    for n in 1..=9 {
        let mut u = Uji::baru();
        u.app.fokus_koor = true;
        u.diam();
        for k in kejadian.chunks(n) {
            u.frame(k.to_vec(), Modifiers::NONE);
        }
        assert_eq!(u.app.masukan, koor, "{n} kejadian per gambar");
    }
}

#[test]
fn tanpa_koordinat_dan_tentang() {
    let mut u = Uji::baru();
    u.klik("Ambil Koordinat dan Deteksi Wilayah");
    assert!(u.ada(TANPA_KOORDINAT));
    u.klik("OK");
    assert!(u.app.dialog.is_none());
    u.klik(APP);
    assert!(u.ada("Hak cipta dilindungi"));
    u.tekan(Key::Escape);
    assert!(u.app.dialog.is_none());
    u.app.tab = 1;
    u.klik("Salin Ringkasan");
    assert!(u.ada("Jalankan PROSES dulu"));
}

#[test]
fn lokasi_baru_mengosongkan() {
    let mut u = Uji::berisi();
    u.klik("⟳  Lokasi Baru");
    assert!(u.app.zona.is_none() && u.app.titik.is_none() && u.app.faktor.is_empty());
    assert!(u.ada("Belum diproses") && u.ada("Peta tampil setelah koordinat diambil"));
}

// ---------------------------------------------------------------- foto layar
/// Alur penuh memakai internet: tempel koordinat -> PROSES -> foto tiap tab ke folder `SURVEI_FOTO`.
/// `cargo test --release foto -- --ignored`
#[test]
#[ignore = "memakai internet"]
fn foto() {
    let folder = std::env::var("SURVEI_FOTO").expect("isi SURVEI_FOTO dengan folder tujuan");
    let koor = std::env::var("SURVEI_KOOR").unwrap_or("-7.2575, 112.7521".into());
    let ctx = egui::Context::default();
    let mut app = App::baru(&ctx).expect("app");
    app.mulai();
    let (w, h) = (UKURAN.0 as usize, UKURAN.1 as usize);
    let mut pelukis = lukis::Pelukis::default();
    let mut kanvas = vec![0u32; w * h];
    let mulai = std::time::Instant::now();
    let mut gambar = |app: &mut App, nama: Option<&str>| {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(UKURAN.0, UKURAN.1))),
            time: Some(mulai.elapsed().as_secs_f64()),
            focused: true,
            ..Default::default()
        };
        let mut hasil = ctx.clone().run_ui(input, |ui| app.bingkai(ui, None));
        pelukis.pasang(&hasil.textures_delta);
        hasil.textures_delta.clear();
        if let Some(nama) = nama {
            let isi = ctx.tessellate(hasil.shapes, 1.0);
            let t = std::time::Instant::now();
            pelukis.lukis(&mut lukis::Kanvas { isi: &mut kanvas, lebar: w, tinggi: h }, 1.0, &isi);
            eprintln!("{nama}: dilukis {:.1} ms", t.elapsed().as_secs_f32() * 1000.0);
            let rgb = kanvas.iter().flat_map(|p| p.to_be_bytes()[1..].to_vec()).collect();
            let g = image::RgbImage::from_raw(w as u32, h as u32, rgb).expect("ukuran");
            g.save(format!("{folder}/{nama}.png")).expect("simpan");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    gambar(&mut app, None);
    gambar(&mut app, Some("0-awal"));
    app.masukan = koor;
    app.proses(); // tanpa analisa -> ambil koordinat dulu, lalu lanjut PROSES
    while app.sibuk && mulai.elapsed().as_secs() < 180 {
        gambar(&mut app, None);
    }
    eprintln!("selesai {:.1} s", mulai.elapsed().as_secs_f32());
    assert!(app.zona.is_some(), "{:?}", app.catatan);
    app.tab = 0;
    for _ in 0..150 {
        gambar(&mut app, None); // tunggu gambar peta
    }
    for (t, nama) in [(0, "1-titik"), (1, "2-density"), (2, "3-faktor")] {
        app.tab = t;
        gambar(&mut app, None);
        gambar(&mut app, Some(nama));
    }
    let k = "bengkel_trad";
    for (d, nama) in [
        (Dialog::Tentang, "4-tentang"),
        (Dialog::Faktor(k, app.faktor[k].join("\n")), "5-ubah"),
        (Dialog::Ekspor("C:\\Contoh\\Survei_Contoh.xlsx".into()), "6-ekspor"),
    ] {
        app.dialog = Some(d);
        for _ in 0..20 {
            gambar(&mut app, None);
        }
        gambar(&mut app, Some(nama));
    }
}
