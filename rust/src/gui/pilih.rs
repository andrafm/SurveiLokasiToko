//! Pilihan wilayah yang bisa diketik untuk menyaring isi (port FilterCombo).
use super::tema::*;
use egui::{Align2, Key, Rect, Sense, Ui};
use survei::wilayah::Daftar;

#[derive(Default)]
pub struct Pilih {
    daftar: Daftar,
    pub teks: String,
    pub kode: Option<String>,
    terbuka: bool,
    /// daftar disaring menurut teks (sesudah mengetik)
    saring: bool,
    /// baris yang disorot dengan panah atas / bawah
    sorot: Option<usize>,
}

impl Pilih {
    pub fn isi(&mut self, d: Daftar) {
        self.daftar = d;
        self.kosong();
    }
    pub fn kosong(&mut self) {
        (self.teks, self.kode, self.terbuka) = (String::new(), None, false);
    }
    fn pasang(&mut self, i: usize) {
        let (k, n) = self.daftar[i].clone();
        (self.kode, self.teks) = (Some(k), n);
    }
    pub fn pilih_kode(&mut self, kode: &str) -> bool {
        let i = self.daftar.iter().position(|x| x.0 == kode);
        i.map(|i| self.pasang(i)).is_some()
    }
    pub fn pilih_nama(&mut self, nama: &str) {
        let n = nama.to_lowercase();
        if let Some(i) = self.daftar.iter().rposition(|x| x.1.to_lowercase() == n) {
            self.pasang(i);
        }
    }
    fn cocok(&self) -> Vec<usize> {
        let t = self.teks.to_lowercase();
        let semua = 0..self.daftar.len();
        let v: Vec<usize> = semua.clone().filter(|&i| self.daftar[i].1.to_lowercase().contains(&t)).collect();
        if self.saring && !v.is_empty() { v } else { semua.collect() }
    }
    /// Teks yang diketik -> kode (nama persis, atau satu-satunya yang cocok). -> true kalau berubah
    fn tetapkan(&mut self) -> bool {
        self.terbuka = false;
        let lama = self.kode.take();
        if let Some(i) = self.daftar.iter().position(|x| x.1 == self.teks) {
            self.pasang(i);
        } else if !self.teks.is_empty() {
            let t = self.teks.to_lowercase();
            let mut v = (0..self.daftar.len()).filter(|&i| self.daftar[i].1.to_lowercase().contains(&t));
            if let (Some(i), None) = (v.next(), v.next()) {
                self.pasang(i);
            }
        }
        self.kode != lama
    }

    /// -> true kalau kode berubah
    pub fn ui(&mut self, ui: &mut Ui, id: &str, lebar: f32) -> bool {
        let id = egui::Id::unique(("wilayah", id));
        let e = egui::TextEdit::singleline(&mut self.teks).id(id).desired_width(lebar);
        let e = e.margin(egui::Margin { left: 8, right: 26, top: 4, bottom: 4 });
        let r = ui.add(e);
        let panah = Rect::from_min_max(egui::pos2(r.rect.right() - 24.0, r.rect.top()), r.rect.max);
        let p = ui.interact(panah, id.with("panah"), Sense::click());
        let warna = if p.hovered() { FG } else { MUTED };
        let c = panah.center();
        let titik = [(-4.0, -2.0), (4.0, -2.0), (0.0, 3.0)].map(|(x, y)| c + egui::vec2(x, y));
        ui.painter().add(egui::Shape::convex_polygon(titik.into(), warna, egui::Stroke::NONE));
        if r.gained_focus() || r.clicked() {
            (self.terbuka, self.saring, self.sorot) = (true, false, None);
        }
        if p.clicked() {
            (self.terbuka, self.saring, self.sorot) = (!self.terbuka, false, None);
            r.request_focus();
        }
        if r.changed() {
            (self.terbuka, self.saring, self.sorot) = (true, true, None);
        }
        if !self.terbuka || self.daftar.is_empty() {
            return if r.lost_focus() { self.tetapkan() } else { false };
        }
        let v = self.cocok();
        let tekan = |k| ui.input(|i| i.key_pressed(k));
        let geser = i32::from(tekan(Key::ArrowDown)) - i32::from(tekan(Key::ArrowUp));
        if geser != 0 {
            let kini = self.sorot.map_or(if geser > 0 { -1 } else { 0 }, |s| s as i32);
            self.sorot = Some((kini + geser).clamp(0, v.len() as i32 - 1) as usize);
        }
        if tekan(Key::Escape) {
            self.terbuka = false;
            return false;
        }
        let mut dipilih = None;
        if let (true, Some(s)) = (tekan(Key::Enter), self.sorot) {
            dipilih = v.get(s).copied();
        }
        let area = egui::Area::new(id.with("daftar"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.rect.left_bottom() + egui::vec2(0.0, 2.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    let gulir = egui::ScrollArea::vertical().max_height(260.0).auto_shrink([false, true]);
                    ui.set_width(r.rect.width() - 10.0);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    gulir.show_rows(ui, 24.0, v.len(), |ui, baris| {
                        for n in baris {
                            let ukuran = egui::vec2(ui.available_width(), 24.0);
                            let (b, resp) = ui.allocate_exact_size(ukuran, Sense::click());
                            if resp.hovered() || self.sorot == Some(n) {
                                ui.painter().rect_filled(b, 3.0, AKSEN);
                            }
                            let nama = &self.daftar[v[n]].1;
                            let b = b.shrink2(egui::vec2(8.0, 0.0));
                            tulis(ui, b, Align2::LEFT_CENTER, nama, huruf(9.0), FG);
                            if resp.clicked() {
                                dipilih = Some(v[n]);
                            }
                        }
                    });
                });
            });
        if let Some(i) = dipilih {
            self.teks = self.daftar[i].1.clone();
            r.surrender_focus();
            return self.tetapkan();
        }
        let di_daftar = ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p));
        let klik_luar = ui.input(|i| i.pointer.any_pressed()) && !di_daftar && !r.contains_pointer() && !p.hovered();
        if klik_luar || (r.lost_focus() && !di_daftar) {
            return self.tetapkan();
        }
        false
    }
}
