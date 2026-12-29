//! Menggambar jendela: kepala, tiga tab, bilah status + log, dan dialog. Susunannya sama dengan app.py.
use super::tema::*;
use super::*;
use egui::{
    pos2, vec2, Align, Align2, Color32, Id, Key, Layout, Margin, Pos2, Rect, Response, ScrollArea, Sense, Shape,
    Stroke, TextEdit, Ui, UiBuilder,
};
use survei::faktor::{status_grup, Butir, MAKS_PER_BUTIR, STRUKTUR};
use survei::TAHUN;

/// yang dikerjakan setelah dialog ditutup
type Pilihan = Box<dyn FnOnce(&mut App)>;
/// jarak antar kartu
const G: f32 = 10.0;
const PROSES: &str = "▶  Proses Density + Faktor Pendukung";
const TAB: [&str; 3] = ["Titik Lokasi & Kriteria", "Density / Kepadatan Penduduk", "Faktor / Market Pendukung"];

/// Isi satu baris (rata tengah tegak) di bidang `r`, dari kiri atau dari kanan
fn lajur(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, kanan: bool, f: impl FnOnce(&mut Ui)) {
    let arah = if kanan { Layout::right_to_left(Align::Center) } else { Layout::left_to_right(Align::Center) };
    let b = UiBuilder::new().id_salt(Id::unique(id)).max_rect(r).layout(arah);
    f(&mut ui.new_child(b));
}

fn garis(ui: &Ui, x: egui::Rangef, y: f32) {
    ui.painter().hline(x, y.round() + 0.5, Stroke::new(1.0, GARIS));
}

fn combo<'a>(ui: &mut Ui, id: &str, lebar: f32, isi: &mut &'a str, opsi: &[&'a str]) -> bool {
    let lama = *isi;
    egui::ComboBox::from_id_salt(id).width(lebar).selected_text(lama).show_ui(ui, |ui| {
        for o in opsi {
            ui.selectable_value(isi, o, *o);
        }
    });
    *isi != lama
}

fn combo_nomor(ui: &mut Ui, id: &str, lebar: f32, n: &mut usize, opsi: &[&str]) -> bool {
    let mut isi = opsi[*n];
    let ganti = combo(ui, id, lebar, &mut isi, opsi);
    *n = opsi.iter().position(|o| *o == isi).unwrap_or(*n);
    ganti
}

fn isian(ui: &mut Ui, lebar: f32, isi: &mut String) -> Response {
    ui.add(TextEdit::singleline(isi).desired_width(lebar).margin(Margin::symmetric(8, 4)))
}

/// Isian angka tebal + satuan di kanannya
fn isian_angka(ui: &mut Ui, lebar: f32, isi: &mut String, satuan: &str) {
    let e = TextEdit::singleline(isi).font(tebal(10.0)).desired_width(lebar);
    ui.add(e.margin(Margin::symmetric(8, 3)));
    label(ui, satuan, huruf(8.0), MUTED);
}

fn paragraf(ui: &mut Ui, r: Rect, id: &str, teks: &str) {
    di(ui, id, r, |ui| {
        ui.add(egui::Label::new(egui::RichText::new(teks).font(huruf(8.0)).color(MUTED)).wrap());
    });
}

fn bagi(r: Rect, n: usize, i: usize, jarak: f32) -> Rect {
    let w = (r.width() - jarak * (n - 1) as f32) / n as f32;
    Rect::from_min_size(pos2(r.left() + i as f32 * (w + jarak), r.top()), vec2(w, r.height()))
}

fn baris(r: Rect, y: f32, tinggi: f32) -> Rect {
    Rect::from_min_size(pos2(r.left(), r.top() + y), vec2(r.width(), tinggi))
}

fn judul_zona(z: usize) -> String {
    format!("Zona {}", py_title(geo::ZONA[z]))
}

impl App {
    pub fn gambar(&mut self, ui: &mut Ui) {
        let semua = ui.max_rect();
        ui.painter().rect_filled(semua, 0.0, BG);
        let (kepala, sisa) = semua.split_top_bottom_at_y(semua.top() + 44.0);
        self.kepala(ui, kepala.shrink2(vec2(14.0, 0.0)));
        garis(ui, semua.x_range(), kepala.bottom());
        let (sisa, status) = sisa.split_top_bottom_at_y(sisa.bottom() - 30.0);
        self.bilah_status(ui, status.shrink2(vec2(14.0, 0.0)));
        let mut badan = sisa.shrink2(vec2(14.0, 0.0));
        if self.log_tampil {
            let (atas, log) = badan.split_top_bottom_at_y(badan.bottom() - 104.0);
            self.kotak_log(ui, log);
            badan = atas;
        }
        let badan = Rect::from_min_max(badan.min + vec2(0.0, G), badan.max - vec2(0.0, 6.0));
        match self.tab {
            0 => self.tab_titik(ui, badan),
            1 => self.tab_density(ui, badan),
            _ => self.tab_faktor(ui, badan),
        }
        self.dialog(ui.ctx());
    }

    // ================================================================ kerangka
    fn kepala(&mut self, ui: &mut Ui, r: Rect) {
        let mut tentang = false;
        lajur(ui, "kepala", r, false, |ui| {
            let logo = ui.add(egui::Image::new((self.ikon[0].id(), vec2(20.0, 20.0))).sense(Sense::click()));
            let judul = label(ui, APP, tebal(12.0), FG);
            label(ui, format!("v{VERSI}  ·  by"), huruf(8.0), REDUP);
            let nama = label(ui, PEMBUAT, ttd(9.0), campur(TTD, BG, 0.5));
            for (i, r) in [logo, judul, nama].into_iter().enumerate() {
                let r = ui.interact(r.rect, Id::unique(("tentang", i)), Sense::click());
                tentang |= r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            }
            ui.add_space(22.0);
            ui.spacing_mut().item_spacing.x = 0.0;
            for (i, t) in TAB.iter().enumerate() {
                let aktif = self.tab == i;
                let g = ui.painter().layout_no_wrap(t.to_string(), if aktif { tebal(9.0) } else { huruf(9.0) }, FG);
                let (b, resp) = ui.allocate_exact_size(vec2(g.size().x + 28.0, r.height()), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, aktif, *t));
                let warna = if aktif || resp.hovered() { FG } else { MUTED };
                ui.painter().galley_with_override_text_color(b.center() - g.size() / 2.0, g, warna);
                if aktif {
                    let bawah = Rect::from_min_max(pos2(b.left() + 10.0, b.bottom() - 2.0), b.max - vec2(10.0, 0.0));
                    ui.painter().rect_filled(bawah, 0.0, AKSEN);
                }
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.simpan_edit();
                    self.tab = i;
                }
            }
        });
        lajur(ui, "kepala-kanan", r, true, |ui| {
            if tombol(ui, "⟳  Lokasi Baru", Jenis::Garis, !self.sibuk) {
                self.lokasi_baru();
            }
        });
        if tentang {
            self.dialog = Some(Dialog::Tentang);
        }
    }

    fn bilah_status(&mut self, ui: &mut Ui, r: Rect) {
        let b = Rect::from_center_size(pos2(r.left() + 80.0, r.center().y), vec2(160.0, 4.0));
        ui.painter().rect_filled(b, 2.0, FIELD);
        let isi = Rect::from_min_size(b.min, vec2(b.width() * (self.kemajuan / 100.0).clamp(0.0, 1.0), 4.0));
        ui.painter().rect_filled(isi, 2.0, AKSEN);
        let t = Rect::from_min_max(pos2(b.right() + 10.0, r.top()), r.max - vec2(120.0, 0.0));
        tulis(ui, t, Align2::LEFT_CENTER, &self.status, huruf(8.0), MUTED);
        lajur(ui, "status", r, true, |ui| {
            let teks = if self.log_tampil { "Sembunyikan log" } else { "Tampilkan log" };
            if tombol_kecil(ui, teks).clicked() {
                self.log_tampil = !self.log_tampil;
            }
        });
    }

    fn kotak_log(&self, ui: &mut Ui, r: Rect) {
        ui.painter().rect(r, 0.0, LOG_BG, Stroke::new(1.0, GARIS), egui::StrokeKind::Inside);
        let kanan = Rect::from_min_max(r.min, r.max - vec2(22.0, 0.0));
        let (atas, bawah) = kanan.split_top_bottom_at_y(r.center().y + 14.0);
        // warna dicampur ke latar = terlihat seperti opacity 45%
        tulis(ui, atas, Align2::RIGHT_BOTTOM, PEMBUAT, ttd(22.0), campur(TTD, LOG_BG, 0.45));
        let t = format!("{APP}  ·  v{VERSI}  ·  © {TAHUN}");
        tulis(ui, bawah, Align2::RIGHT_TOP, &t, huruf(8.0), campur(MUTED, LOG_BG, 0.45));
        let kiri = Rect::from_min_max(r.min + vec2(9.0, 5.0), r.max - vec2(260.0, 5.0));
        di(ui, "log", kiri, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show_rows(
                ui,
                15.0,
                self.catatan.len(),
                |ui, baris| {
                    for s in &self.catatan[baris] {
                        let (b, _) = ui.allocate_exact_size(vec2(ui.available_width(), 15.0), Sense::hover());
                        tulis(ui, b, Align2::LEFT_CENTER, s, egui::FontId::monospace(12.0), MUTED);
                    }
                },
            );
        });
    }

    // ================================================================ tab 1
    fn tab_titik(&mut self, ui: &mut Ui, r: Rect) {
        self.kartu_titik(ui, baris(r, 0.0, 166.0));
        let dua = baris(r, 166.0 + G, 168.0);
        self.kartu_jalan(ui, bagi(dua, 2, 0, G));
        self.kartu_penduduk(ui, bagi(dua, 2, 1, G));

        let aksi = baris(r, dua.bottom() - r.top() + G, 32.0);
        lajur(ui, "aksi", aksi, false, |ui| {
            label(ui, "Radius density", huruf(9.0), MUTED);
            if combo_nomor(ui, "radius", 80.0, &mut self.radius, &RADIUS.map(|r| r.0)) {
                if let Some(t) = self.titik {
                    self.panaskan(t);
                }
            }
            let teks = if self.memproses { "Sedang memproses..." } else { PROSES };
            let t = Tombol { teks, jenis: Jenis::Utama, pt: 10.0, pad: vec2(18.0, 6.0), aktif: !self.sibuk };
            if ui.add(t).clicked() {
                self.proses();
            }
        });
        lajur(ui, "aksi-kanan", aksi, true, |ui| {
            if tombol(ui, "Salin Titik Lokasi & Kriteria", Jenis::Garis, true) {
                self.salin_titik();
            }
            ui.add_space(6.0);
            ui.checkbox(&mut self.satuan, "Salin dengan satuan (Unit/Toko)");
        });

        let bawah = Rect::from_min_max(pos2(r.left(), aksi.bottom() + G), r.max);
        self.kartu_ringkasan(ui, bagi(bawah, 2, 0, G));
        self.kartu_peta(ui, bagi(bawah, 2, 1, G));
    }

    fn kartu_titik(&mut self, ui: &mut Ui, r: Rect) {
        const L: f32 = 180.0;
        kartu(ui, "titik", r, "Titik Lokasi", "", |ui| {
            let r = ui.max_rect();
            let kiri = |b: Rect| b.split_left_right_at_x(b.left() + L);
            let (a, b) = kiri(baris(r, 0.0, 28.0));
            tulis(ui, a, Align2::LEFT_CENTER, "Link Google Maps / koordinat", huruf(9.0), MUTED);
            let mut mulai = false;
            lajur(ui, "koor-tombol", b, true, |ui| {
                if tombol(ui, "Buka Maps", Jenis::Garis, true) {
                    self.buka_maps();
                }
                mulai = tombol(ui, "Ambil Koordinat dan Deteksi Wilayah", Jenis::Utama, !self.sibuk);
                let e = isian(ui, ui.available_width(), &mut self.masukan);
                if std::mem::take(&mut self.fokus_koor) {
                    e.request_focus();
                }
                mulai |= e.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            });
            if mulai {
                self.ambil_dan_deteksi(false);
            }

            let (a, b) = kiri(baris(r, 36.0, 28.0));
            tulis(ui, a, Align2::LEFT_CENTER, "Koordinat", huruf(9.0), MUTED);
            let koor = self.teks_koordinat().unwrap_or("-".into());
            let (k, b) = b.split_left_right_at_x(b.left() + 190.0);
            tulis(ui, k, Align2::LEFT_CENTER, &koor, tebal(10.0), NILAI);
            lajur(ui, "alamat", b, false, |ui| {
                label(ui, "Alamat", huruf(9.0), MUTED);
                isian(ui, ui.available_width(), &mut self.alamat);
            });

            let (a, _) = kiri(baris(r, 90.0, 28.0));
            tulis(ui, a, Align2::LEFT_CENTER, "Wilayah", huruf(9.0), MUTED);
            let (_, nama) = kiri(baris(r, 70.0, 18.0));
            let (_, isi) = kiri(baris(r, 90.0, 28.0));
            for (i, n) in ["Provinsi", "Kota / Kabupaten", "Kecamatan", "Kelurahan / Desa"].iter().enumerate() {
                tulis(ui, bagi(nama, 4, i, 6.0), Align2::LEFT_CENTER, n, huruf(8.0), MUTED);
                let b = bagi(isi, 4, i, 6.0);
                if di(ui, ("wil", i), b, |ui| self.wil[i].ui(ui, n, b.width())) {
                    self.pilih_wilayah(i);
                }
            }
        });
    }

    fn kartu_jalan(&mut self, ui: &mut Ui, r: Rect) {
        kartu(ui, "jalan", r, "Kriteria Jalan", "", |ui| {
            let r = ui.max_rect();
            for (n, teks) in ["Traffic motor (5 menit)", "Speed motor"].iter().enumerate() {
                tulis(ui, kolom(baris(r, 0.0, 28.0), n).0, Align2::LEFT_CENTER, teks, huruf(9.0), MUTED);
            }
            for (n, teks) in ["Jalur depan toko", "Separator & U-Turn"].iter().enumerate() {
                tulis(ui, kolom(baris(r, 33.0, 28.0), n).0, Align2::LEFT_CENTER, teks, huruf(9.0), MUTED);
            }
            let sel = |y, n| kolom(baris(r, y, 28.0), n).1;
            lajur(ui, "traffic", sel(0.0, 0), false, |ui| isian_angka(ui, 84.0, &mut self.traffic, "motor"));
            lajur(ui, "speed", sel(0.0, 1), false, |ui| isian_angka(ui, 84.0, &mut self.speed, "km/jam"));
            lajur(ui, "jalur", sel(33.0, 0), false, |ui| {
                combo(ui, "jalur", 140.0, &mut self.jalur, &JALUR);
            });
            lajur(ui, "separator", sel(33.0, 1), false, |ui| {
                combo(ui, "separator", 140.0, &mut self.separator, &SEPARATOR);
            });
            let info = Rect::from_min_max(pos2(r.left(), r.top() + 68.0), r.max);
            paragraf(ui, info, "info-jalan", &self.info_jalan);
        });
    }

    fn kartu_penduduk(&mut self, ui: &mut Ui, r: Rect) {
        kartu(ui, "penduduk", r, "Kriteria Penduduk", "", |ui| {
            let r = ui.max_rect();
            let (a, b) = kolom(baris(r, 0.0, 28.0), 0);
            tulis(ui, a, Align2::LEFT_CENTER, "Density per kecamatan", huruf(9.0), MUTED);
            lajur(ui, "density", b, false, |ui| isian_angka(ui, 96.0, &mut self.density, "penduduk"));
            let (a, b) = kolom(baris(r, 0.0, 28.0), 1);
            tulis(ui, a, Align2::LEFT_CENTER, "Market share", huruf(9.0), MUTED);
            let ms = match self.market_share() {
                0 => "-".into(),
                n => format!("{} Ban per bulan", fmt(n)),
            };
            tulis(ui, b, Align2::LEFT_CENTER, &ms, tebal(10.0), NILAI);
            let (a, b) = kolom(baris(r, 33.0, 28.0), 0);
            tulis(ui, a, Align2::LEFT_CENTER, "Type perumahan", huruf(9.0), MUTED);
            lajur(ui, "tipe", b, false, |ui| {
                label(ui, self.tipe, tebal(10.0), NILAI);
                let t = tombol_kecil(ui, "ubah");
                egui::Popup::menu(&t).show(|ui| {
                    for x in TYPE_PERUMAHAN {
                        if ui.button(x).clicked() {
                            (self.tipe, self.alasan_type) = (x, "dipilih manual".into());
                        }
                    }
                });
            });
            let info = Rect::from_min_max(pos2(r.left(), r.top() + 68.0), r.max);
            let kosong = self.penduduk.is_none() && self.tipe == "-";
            let teks = if kosong { "Sumber: -".into() } else { self.info_penduduk() };
            paragraf(ui, info, "info-penduduk", &teks);
        });
    }

    fn kartu_ringkasan(&mut self, ui: &mut Ui, r: Rect) {
        let nama_r = RADIUS[self.radius].0;
        let info = match &self.zona {
            None => "Belum diproses".to_string(),
            Some(_) if self.radius_pakai > self.radius_m() => {
                format!("Radius {nama_r}  ·  nama jalan dicari sampai {} m", fmt(self.radius_pakai))
            }
            Some(_) => format!("Radius {nama_r}"),
        };
        kartu(ui, "ringkasan", r, "Ringkasan Hasil", &info, |ui| {
            let r = ui.max_rect();
            let (ubin, bawah) = r.split_top_bottom_at_y(r.bottom() - 34.0);
            let t = (ubin.height() - 8.0) / 2.0;
            for z in 0..4 {
                let b = bagi(baris(ubin, (z / 2) as f32 * (t + 8.0), t), 2, z % 2, 8.0);
                ui.painter().rect(b, 0.0, UBIN, Stroke::new(1.0, GARIS), egui::StrokeKind::Inside);
                let i = b.shrink2(vec2(11.0, 8.0));
                let d = self.zona.as_ref().map(|x| &x[z]);
                tulis(ui, i, Align2::LEFT_TOP, "●", huruf(9.0), WARNA_ZONA[z]);
                let n = Rect::from_min_max(i.min + vec2(17.0, 0.0), i.max);
                tulis(ui, n, Align2::LEFT_TOP, &judul_zona(z), tebal(9.0), MUTED);
                let jalan = d.map_or(String::new(), |d| format!("{} jalan", d.rows.len()));
                tulis(ui, i, Align2::RIGHT_TOP, &jalan, huruf(8.0), REDUP);
                let angka = Rect::from_min_max(i.min + vec2(0.0, 18.0), i.max);
                let (angka, ket) = angka.split_top_bottom_at_y(angka.top() + 30.0);
                let (a, k) = match d {
                    None => ("-".into(), "density · market -".into()),
                    Some(d) => {
                        let akses = AKSES[self.akses[z]].0.to_lowercase();
                        (fmt(d.density), format!("unit density  ·  market {} unit ({akses})", fmt(d.market)))
                    }
                };
                tulis(ui, angka, Align2::LEFT_CENTER, &a, tebal(16.0), FG);
                tulis(ui, ket, Align2::LEFT_TOP, &k, huruf(8.0), MUTED);
            }
            let bawah = Rect::from_min_max(bawah.min + vec2(0.0, 6.0), bawah.max);
            tulis(ui, bawah, Align2::LEFT_CENTER, "Total market density", huruf(9.0), MUTED);
            let n = Rect::from_min_max(bawah.min + vec2(140.0, 0.0), bawah.max);
            tulis(ui, n, Align2::LEFT_CENTER, &self.teks_total(), tebal(13.0), NILAI);
            if self.zona.is_some() {
                let s = STRUKTUR.map(|g| format!("{}: {}", g.1, status_grup(&self.faktor, g.2)));
                let n = Rect::from_min_max(bawah.min + vec2(260.0, 0.0), bawah.max);
                tulis(ui, n, Align2::RIGHT_CENTER, &s.join("  ·  "), huruf(8.0), MUTED);
            }
        });
    }

    fn teks_total(&self) -> String {
        self.total_market().map_or("-".into(), |t| format!("{} Unit", fmt(t)))
    }

    fn kartu_peta(&mut self, ui: &mut Ui, r: Rect) {
        let hak = "Peta: Esri, HERE, Garmin, © OpenStreetMap";
        kartu(ui, "peta", r, "Peta Lokasi & Zona", hak, |ui| self.peta(ui, ui.max_rect()));
    }

    fn peta(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 0.0, PETA);
        let Some((lat, lon)) = self.titik else {
            let t = "Peta tampil setelah koordinat diambil";
            p.text(r.center(), Align2::CENTER_CENTER, t, huruf(9.0), REDUP);
            return;
        };
        let (rad, c) = (self.radius_m(), r.center());
        let lingkar = 0.40 * r.width().min(r.height()); // radius lingkaran di layar
        let ppp = ui.ctx().pixels_per_point();
        let px = |x: f32| (x * ppp).round() as u32;
        let id = ((lat * 1e6).round() as i64, (lon * 1e6).round() as i64, rad, px(r.width()), px(r.height()));
        if let Some((_, g)) = self.peta.iter().find(|x| x.0 == id) {
            p.image(g.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            // diminta setelah ukuran jendela diam sebentar (tidak mengunduh saat jendela sedang ditarik)
            let kini = ui.input(|i| i.time);
            if self.peta_ukuran.0 != id {
                self.peta_ukuran = (id, kini);
            }
            if kini - self.peta_ukuran.1 >= 0.15 {
                let res = rad as f64 / lat.to_radians().cos() / f64::from(lingkar * ppp); // meter per piksel
                self.ambil_peta(id, res);
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(160));
            }
        }
        let arah = |derajat: f32, jauh: f32| {
            let t = derajat.to_radians();
            c + vec2(t.sin(), -t.cos()) * lingkar * jauh
        };
        for sudut in [45.0, 135.0, 225.0, 315.0] {
            p.extend(Shape::dashed_line(&[c, arah(sudut, 1.0)], Stroke::new(1.0, GARIS_KUAT), 4.0, 3.0));
        }
        p.circle_stroke(c, lingkar, Stroke::new(2.0, AKSEN));
        for (z, sudut) in [(2, 0.0), (3, 90.0), (1, 180.0), (0, 270.0)] {
            let nama = py_title(geo::ZONA[z]);
            p.text(arah(sudut, 0.62), Align2::CENTER_CENTER, nama, tebal(9.0), WARNA_ZONA[z]);
        }
        let pin = Rect::from_min_size(c - vec2(10.0, 20.0), vec2(20.0, 20.0));
        p.image(self.ikon[0].id(), pin, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        let t = format!("Radius {}", RADIUS[self.radius].0);
        p.text(r.max - vec2(8.0, 6.0), Align2::RIGHT_BOTTOM, t, huruf(8.0), MUTED);
    }

    // ================================================================ tab 2
    fn tab_density(&mut self, ui: &mut Ui, r: Rect) {
        let atas = baris(r, 0.0, 28.0);
        lajur(ui, "density-atas", atas, false, |ui| {
            let radius = if self.zona.is_some() { format!("  ·  Radius {}", RADIUS[self.radius].0) } else { String::new() };
            label(ui, format!("Density / Kepadatan Penduduk{radius}"), tebal(11.0), FG);
            ui.add_space(6.0);
            let t = "Klik sel lalu Ctrl+C untuk menyalin  ·  klik dua kali untuk mengubah";
            label(ui, t, huruf(8.0), REDUP);
        });
        lajur(ui, "density-kanan", atas, true, |ui| {
            self.minta_ekspor |= tombol(ui, "Export Excel", Jenis::Garis, true);
            if tombol(ui, "Salin Ringkasan", Jenis::Garis, true) {
                self.salin_ringkas();
            }
        });
        let tengah = Rect::from_min_max(pos2(r.left(), atas.bottom() + 8.0), r.max - vec2(0.0, 34.0));
        for z in 0..4 {
            self.kartu_zona(ui, bagi(tengah, 4, z, 8.0), z);
        }
        let bawah = Rect::from_min_max(pos2(r.left(), tengah.bottom() + 6.0), r.max);
        tulis(ui, bawah, Align2::LEFT_CENTER, "Total market density", huruf(10.0), MUTED);
        let n = Rect::from_min_max(bawah.min + vec2(155.0, 0.0), bawah.max);
        tulis(ui, n, Align2::LEFT_CENTER, &self.teks_total(), tebal(13.0), NILAI);
        let t = "Market density = Density × 75% (akses mudah) atau 50% (akses sulit)";
        tulis(ui, bawah, Align2::RIGHT_CENTER, t, huruf(8.0), REDUP);

        // Ctrl+C: salin kolom yang diklik dari baris terpilih
        let salin = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        if let (true, None, None, Some((z, unit))) = (salin, &self.edit, &self.dialog, self.klik_akhir) {
            let n = self.zona.as_ref().map_or(0, |x| x[z].rows.len());
            let b: Vec<usize> = self.pilihan[z].iter().copied().filter(|&i| i < n).collect();
            if !b.is_empty() {
                self.salin_kolom(z, unit, Some(b));
            }
        }
    }

    fn kartu_zona(&mut self, ui: &mut Ui, r: Rect, z: usize) {
        let isi = bingkai(ui, r, Some(WARNA_ZONA[z]));
        let kepala = baris(isi, -2.0, 24.0);
        tulis(ui, kepala, Align2::LEFT_CENTER, "●", huruf(10.0), WARNA_ZONA[z]);
        let n = Rect::from_min_max(kepala.min + vec2(18.0, 0.0), kepala.max);
        tulis(ui, n, Align2::LEFT_CENTER, &judul_zona(z), tebal(10.0), FG);
        lajur(ui, ("zona-kepala", z), kepala, true, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (teks, unit) in [("Salin unit", true), ("Salin jalan", false)] {
                if tombol_kecil(ui, teks).clicked() {
                    self.salin_kolom(z, unit, None);
                }
            }
        });
        let tabel = Rect::from_min_max(pos2(isi.left(), kepala.bottom() + 6.0), isi.max - vec2(0.0, 92.0));
        self.tabel(ui, tabel, z);

        garis(ui, isi.x_range(), tabel.bottom() + 6.0);
        let d = self.zona.as_ref().map(|x| (x[z].density, x[z].market));
        let unit = |n: Option<i64>| n.map_or("-".into(), |n| format!("{} Unit", fmt(n)));
        let kaki = Rect::from_min_max(pos2(isi.left(), tabel.bottom() + 12.0), isi.max);
        let nilai = [Some(unit(d.map(|d| d.0))), None, Some(unit(d.map(|d| d.1)))];
        for (i, (nama, v)) in ["Density", "Akses transportasi", "Market density"].iter().zip(nilai).enumerate() {
            let b = baris(kaki, i as f32 * 27.0, 26.0);
            tulis(ui, b, Align2::LEFT_CENTER, nama, huruf(9.0), MUTED);
            match v {
                Some(v) => tulis(ui, b, Align2::RIGHT_CENTER, &v, tebal(10.0), NILAI),
                None => lajur(ui, ("akses", z), b, true, |ui| {
                    if combo_nomor(ui, "akses", 90.0, &mut self.akses[z], &AKSES.map(|a| a.0)) {
                        self.hitung_market();
                    }
                }),
            }
        }
    }

    fn tabel(&mut self, ui: &mut Ui, r: Rect, z: usize) {
        const T: f32 = 24.0;
        const NO: f32 = 34.0;
        const UNIT: f32 = 80.0;
        let sel = |b: Rect, k: usize| match k {
            0 => Rect::from_min_max(b.min, pos2(b.left() + NO, b.bottom())),
            1 => Rect::from_min_max(pos2(b.left() + NO, b.top()), pos2(b.right() - UNIT, b.bottom())),
            _ => Rect::from_min_max(pos2(b.right() - UNIT, b.top()), b.max),
        };
        let kepala = baris(r, 0.0, T);
        let badan = Rect::from_min_max(pos2(r.left(), kepala.bottom() + 1.0), r.max);
        let n = self.zona.as_ref().map_or(0, |x| x[z].rows.len() + 1); // + baris "tambah jalan"
        let penuh = n as f32 * T > badan.height();
        let kiri = Rect::from_min_max(kepala.min, kepala.max - vec2(if penuh { 10.0 } else { 0.0 }, 0.0));
        ui.painter().rect_filled(kepala, 0.0, FIELD);
        let rata = [Align2::CENTER_CENTER, Align2::LEFT_CENTER, Align2::RIGHT_CENTER];
        for (k, t) in ["No", "Nama Jalan / Gang", "Hunian"].iter().enumerate() {
            tulis(ui, sel(kiri, k).shrink2(vec2(5.0, 0.0)), rata[k], t, tebal(8.0), MUTED);
        }
        let mut selesai = false;
        di(ui, ("tabel", z), badan, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical().auto_shrink(false).show_rows(ui, T, n, |ui, nomor| {
                for i in nomor {
                    let (b, resp) = ui.allocate_exact_size(vec2(ui.available_width(), T), Sense::click());
                    let Some(zona) = &self.zona else { return };
                    let data = zona[z].rows.get(i);
                    let dipilih = self.pilihan[z].contains(&i);
                    let latar = if dipilih { PILIH } else if i % 2 == 1 { GANJIL } else { PANEL };
                    ui.painter().rect_filled(b, 0.0, latar);
                    let teks = match data {
                        Some((nama, unit)) => [(i + 1).to_string(), nama.clone(), format!("{} Unit", fmt(*unit))],
                        None => ["+".into(), "tambah jalan".into(), String::new()],
                    };
                    let warna = if data.is_some() { FG } else { REDUP };
                    for (k, t) in teks.iter().enumerate() {
                        tulis(ui, sel(b, k).shrink2(vec2(5.0, 0.0)), rata[k], t, huruf(9.0), warna);
                    }
                    let kursor = resp.interact_pointer_pos().unwrap_or(b.min);
                    let di_unit = kursor.x >= b.right() - UNIT;
                    if resp.double_clicked() && kursor.x >= b.left() + NO {
                        let (nama, unit) = data.cloned().unwrap_or_default();
                        let unit = if unit == 0 { String::new() } else { unit.to_string() };
                        let isi = if di_unit { unit } else { nama };
                        self.edit = Some(Edit { zona: z, baris: i, nama: !di_unit, isi, baru: true });
                    } else if resp.clicked() {
                        self.pilih_baris(z, i, ui.input(|i| i.modifiers));
                        self.klik_akhir = Some((z, di_unit));
                    }
                    if self.edit.as_ref().is_some_and(|e| e.zona == z && e.baris == i) {
                        selesai |= self.isian_sel(ui, |nama| sel(b, if nama { 1 } else { 2 }));
                    }
                }
            });
        });
        if selesai {
            self.simpan_edit();
        }
    }

    fn pilih_baris(&mut self, z: usize, i: usize, m: egui::Modifiers) {
        let p = &mut self.pilihan[z];
        if m.shift {
            let awal = p.first().copied().unwrap_or(i);
            *p = (awal.min(i)..=awal.max(i)).collect();
        } else if m.command {
            if !p.remove(&i) {
                p.insert(i);
            }
        } else {
            *p = [i].into();
        }
    }

    /// Kotak isian di atas sel yang diklik dua kali -> true kalau selesai (Enter / klik di luar)
    fn isian_sel(&mut self, ui: &mut Ui, sel: impl Fn(bool) -> Rect) -> bool {
        let Some(e) = &mut self.edit else { return false };
        let mut r = sel(e.nama);
        r.min.x = r.min.x.min(r.max.x - 120.0);
        let id = Id::unique("isian-sel");
        let panjang = e.isi.chars().count();
        let t = TextEdit::singleline(&mut e.isi).id(id).margin(Margin::symmetric(5, 2));
        let resp = ui.put(r, t);
        if std::mem::take(&mut e.baru) {
            resp.request_focus();
            let mut s = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            let semua = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(panjang));
            s.cursor.set_char_range(Some(semua));
            s.store(ui.ctx(), id);
            return false;
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.edit = None;
            return false;
        }
        resp.lost_focus()
    }

    // ================================================================ tab 3
    fn tab_faktor(&mut self, ui: &mut Ui, r: Rect) {
        let atas = baris(r, 0.0, 28.0);
        lajur(ui, "faktor-atas", atas, false, |ui| {
            label(ui, "Faktor / Market Pendukung  ·  Radius 500m", tebal(11.0), FG);
            ui.add_space(16.0);
            label(ui, "Kelas Jalan", huruf(9.0), MUTED);
            combo(ui, "kelas", 150.0, &mut self.kelas, &KELAS_JALAN);
            label(ui, &self.info_kelas, huruf(8.0), REDUP);
        });
        lajur(ui, "faktor-kanan", atas, true, |ui| {
            self.minta_ekspor |= tombol(ui, "Export Excel", Jenis::Garis, true);
            if tombol(ui, "Salin Faktor Pendukung", Jenis::Garis, true) {
                self.salin_faktor();
            }
            label(ui, "klik dua kali butir untuk mengubah", huruf(8.0), REDUP);
        });
        let badan = Rect::from_min_max(pos2(r.left(), atas.bottom() + 8.0), r.max);
        let (kiri, kanan) = (bagi(badan, 2, 0, G), bagi(badan, 2, 1, G));
        let (a, b) = kiri.split_top_bottom_at_y(kiri.top() + (kiri.height() - G) * 0.64);
        let b = Rect::from_min_max(b.min + vec2(0.0, G), b.max);
        for ((_, judul, items), r) in STRUKTUR.iter().zip([a, b, kanan]) {
            self.kartu_faktor(ui, r, judul, items);
        }
    }

    fn kartu_faktor(&mut self, ui: &mut Ui, r: Rect, judul: &str, items: &[Butir]) {
        ui.painter().rect(r, 0.0, PANEL, Stroke::new(1.0, GARIS), egui::StrokeKind::Inside);
        let i = r.shrink2(vec2(15.0, 0.0));
        lajur(ui, ("grup", judul), baris(i, 8.0, 28.0), false, |ui| {
            label(ui, judul, tebal(12.0), FG);
            let ada = status_grup(&self.faktor, items) == "Ada";
            if ada || self.zona.is_some() {
                let (t, w, latar) = if ada { ("ADA", ADA, ADA_BG) } else { ("TIDAK ADA", MUTED, FIELD) };
                let g = ui.painter().layout_no_wrap(t.into(), tebal(8.0), w);
                let (b, _) = ui.allocate_exact_size(g.size() + vec2(16.0, 4.0), Sense::hover());
                ui.painter().rect_filled(b, 3.0, latar);
                ui.painter().galley(b.min + vec2(8.0, 2.0), g, w);
            }
        });
        let badan = Rect::from_min_max(pos2(i.left(), i.top() + 40.0), i.max - vec2(0.0, 2.0));
        let t = badan.height() / items.len() as f32;
        for (n, b) in items.iter().enumerate() {
            let y = n as f32 * t;
            if n > 0 {
                garis(ui, badan.x_range(), badan.top() + y);
            }
            self.butir(ui, baris(badan, y + 2.0, t - 3.0), b);
        }
    }

    fn butir(&mut self, ui: &mut Ui, r: Rect, b: &Butir) {
        let resp = ui.interact(r, Id::unique(("butir", b.0)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(r, 0.0, HOVER);
        }
        let i = r.shrink2(vec2(0.0, 4.0));
        let ada_hasil = self.zona.is_some();
        let nama = self.faktor.get(b.0).map_or(&[][..], |v| v);
        tulis(ui, i, Align2::LEFT_TOP, b.2, tebal(10.0), FG);
        if ada_hasil || !nama.is_empty() {
            let w = if nama.is_empty() { REDUP } else { NILAI };
            tulis(ui, i, Align2::RIGHT_TOP, &format!("{} Toko", nama.len()), tebal(10.0), w);
        }
        // spasi tak-putus di dalam nama -> baris hanya patah di antara nama
        let (teks, w) = match (nama.is_empty(), ada_hasil) {
            (false, _) => {
                let v: Vec<String> = nama.iter().map(|n| n.replace(' ', "\u{a0}")).collect();
                (v.join("   ·   "), FG)
            }
            (true, true) => ("Tidak ada dalam radius pencarian".into(), REDUP),
            (true, false) => ("-".into(), REDUP),
        };
        let g = ui.painter().layout(teks, huruf(9.0), w, i.width() - 4.0);
        ui.painter().with_clip_rect(r).galley(i.min + vec2(0.0, 21.0), g, w);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).double_clicked() {
            self.dialog = Some(Dialog::Faktor(b.0, nama.join("\n")));
        }
    }

    // ================================================================ dialog
    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let tentang = matches!(d, Dialog::Tentang);
        let bingkai = egui::Frame::window(&ctx.global_style())
            .fill(if tentang { PANEL } else { BG })
            .inner_margin(Margin::symmetric(24, 18));
        // yang dipilih: None = tetap terbuka
        let mut tutup: Option<Pilihan> = None;
        let batal = || -> Option<Pilihan> { Some(Box::new(|_| ())) };
        let (enter, ctrl) = ctx.input(|i| (i.key_pressed(Key::Enter), i.modifiers.command));
        let kanan = Layout::right_to_left(Align::Center);
        let m = egui::Modal::new(Id::unique("dialog")).frame(bingkai).show(ctx, |ui| match &mut d {
            Dialog::Tentang => {
                ui.set_width(420.0);
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add(egui::Image::new((self.ikon[1].id(), vec2(64.0, 64.0))));
                    label(ui, APP, tebal(14.0), FG);
                    label(ui, format!("Versi {VERSI}"), huruf(9.0), MUTED);
                    ui.add_space(6.0);
                    label(ui, PEMBUAT, ttd(22.0), campur(TTD, PANEL, 0.8));
                    label(ui, format!("© {TAHUN} {PEMBUAT}. Hak cipta dilindungi."), huruf(8.0), MUTED);
                    ui.separator();
                    let t = "Sumber data: Dukcapil Kemendagri (penduduk), HERE via GIS Kemendagri (jalan),\n\
                             OpenStreetMap (bangunan & jalan), Esri (nama tempat & peta).\n\
                             Angka traffic, speed & density adalah estimasi dari data peta.";
                    label(ui, t, huruf(8.0), REDUP);
                    ui.add_space(8.0);
                    if tombol(ui, "Tutup", Jenis::Utama, true) || enter {
                        tutup = batal();
                    }
                });
            }
            Dialog::Pesan(t) => {
                ui.set_width(380.0);
                label(ui, APP, tebal(12.0), FG);
                label(ui, t.as_str(), huruf(9.0), FG);
                ui.add_space(6.0);
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if tombol(ui, "OK", Jenis::Utama, true) || enter {
                        tutup = batal();
                    }
                });
            }
            Dialog::Faktor(k, isi) => {
                ui.set_width(420.0);
                let nama = STRUKTUR.iter().flat_map(|g| g.2).find(|b| b.0 == *k).map_or("", |b| b.2);
                label(ui, nama, tebal(12.0), FG);
                let t = format!("Satu nama per baris, maksimal {MAKS_PER_BUTIR}. Kosongkan bila tidak ada.");
                label(ui, t, huruf(8.0), MUTED);
                let e = TextEdit::multiline(isi).font(huruf(10.0)).desired_rows(MAKS_PER_BUTIR + 1);
                let e = ui.add(e.id(Id::unique("isian-faktor")).desired_width(f32::INFINITY).margin(8));
                if ui.memory(|m| m.focused().is_none()) {
                    e.request_focus();
                }
                ui.add_space(4.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), kanan, |ui| {
                    if tombol(ui, "Simpan", Jenis::Utama, true) || (enter && ctrl) {
                        let bersih = |s: &str| s.trim_matches([' ', ';', '\t', '\r']).to_string();
                        let v: Vec<String> = isi.lines().map(bersih).filter(|s| !s.is_empty()).collect();
                        let k = *k;
                        tutup = Some(Box::new(move |a| {
                            a.faktor.insert(k, v.into_iter().take(MAKS_PER_BUTIR).collect());
                        }));
                    }
                    if tombol(ui, "Batal", Jenis::Garis, true) {
                        tutup = batal();
                    }
                });
            }
            Dialog::Ekspor(p) => {
                ui.set_width(460.0);
                label(ui, "Excel berhasil disimpan", tebal(12.0), FG);
                let t = |o: Option<&std::ffi::OsStr>| o.unwrap_or_default().to_string_lossy().into_owned();
                label(ui, t(p.file_name()), huruf(10.0), FG);
                label(ui, t(p.parent().map(Path::as_os_str)), huruf(8.0), MUTED);
                ui.add_space(6.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), kanan, |ui| {
                    if tombol(ui, "Tutup", Jenis::Garis, true) {
                        tutup = batal();
                    }
                    let folder = tombol(ui, "Tampilkan di Folder", Jenis::Garis, true);
                    let buka = tombol(ui, "Buka di Excel", Jenis::Utama, true) || enter;
                    if folder || buka {
                        let p = p.clone();
                        tutup = Some(Box::new(move |a| a.buka_ekspor(&p, folder)));
                    }
                });
            }
        });
        match tutup {
            Some(f) => f(self),
            None if m.should_close() && !matches!(d, Dialog::Faktor(..)) => {}
            None if ctx.input(|i| i.key_pressed(Key::Escape)) => {}
            None => self.dialog = Some(d),
        }
    }
}

/// Kartu kriteria: dua pasang (label, isi) dalam satu baris
fn kolom(r: Rect, n: usize) -> (Rect, Rect) {
    let b = bagi(r, 2, n, 12.0);
    b.split_left_right_at_x(b.left() + if n == 0 { 150.0 } else { 130.0 })
}
