//! Tema gelap (port core/tema.py): warna, huruf, tombol, kartu. Ukuran huruf dalam pt seperti versi Tk.
use egui::{Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui};
use std::sync::Arc;

const fn w(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub const BG: Color32 = w(0x1c1f24);
pub const PANEL: Color32 = w(0x24282f);
pub const FIELD: Color32 = w(0x2c313a);
pub const HOVER: Color32 = w(0x323843);
pub const GARIS: Color32 = w(0x353b46);
pub const GARIS_KUAT: Color32 = w(0x4a5261);
pub const FG: Color32 = w(0xe7eaef);
pub const MUTED: Color32 = w(0x8a93a0);
pub const REDUP: Color32 = w(0x5f6774);
pub const AKSEN: Color32 = w(0x4c8dff);
pub const AKSEN_HOVER: Color32 = w(0x669eff);
pub const AKSEN_TEKAN: Color32 = w(0x3a76e0);
pub const NILAI: Color32 = w(0x8fb8ff);
pub const PILIH: Color32 = w(0x2f4a78);
pub const LOG_BG: Color32 = w(0x181a1f);
pub const TTD: Color32 = w(0xc9d3e0);
pub const UBIN: Color32 = w(0x292e36);
pub const GANJIL: Color32 = w(0x282c34);
pub const PETA: Color32 = w(0x15171b);
pub const ADA: Color32 = w(0x7fd4a8);
pub const ADA_BG: Color32 = w(0x2a453f);
/// urutan `geo::ZONA`: Barat, Selatan, Utara, Timur
pub const WARNA_ZONA: [Color32; 4] = [w(0xe0a43c), w(0x3fb6a8), w(0x5b9dff), w(0xa685f0)];

/// Campur warna ke latar; kuat 0.45 = terlihat seperti tulisan dengan opacity 45%
pub fn campur(warna: Color32, latar: Color32, kuat: f32) -> Color32 {
    latar.lerp_to_gamma(warna, kuat)
}

pub fn huruf(pt: f32) -> FontId {
    FontId::proportional(pt * 4.0 / 3.0)
}
pub fn tebal(pt: f32) -> FontId {
    FontId::new(pt * 4.0 / 3.0, FontFamily::Name("tebal".into()))
}
pub fn ttd(pt: f32) -> FontId {
    FontId::new(pt * 4.0 / 3.0, FontFamily::Name("ttd".into()))
}

/// Huruf diambil dari Windows (tidak ikut di dalam exe)
fn pasang_huruf(ctx: &egui::Context) -> Result<(), String> {
    let folder = std::env::var_os("SystemRoot")
        .map_or_else(|| "C:\\Windows".into(), std::path::PathBuf::from)
        .join("Fonts");
    let mut f = egui::FontDefinitions::empty();
    for (kunci, berkas) in [
        ("biasa", "segoeui.ttf"),
        ("tebal", "seguisb.ttf"),
        ("arial", "arial.ttf"),
        ("mono", "consola.ttf"),
        ("ttd", "Inkfree.ttf"),
        ("simbol", "seguisym.ttf"),
    ] {
        let perlu = kunci != "arial" || !f.font_data.contains_key("biasa");
        if let (true, Ok(isi)) = (perlu, std::fs::read(folder.join(berkas))) {
            f.font_data.insert(kunci.into(), Arc::new(egui::FontData::from_owned(isi)));
        }
    }
    let ada = |urut: &[&str]| -> Vec<String> {
        urut.iter().filter(|k| f.font_data.contains_key(**k)).map(|k| k.to_string()).collect()
    };
    let dasar = ada(&["biasa", "arial", "simbol"]);
    if dasar.is_empty() {
        return Err(format!("Huruf Windows tidak ditemukan di {}", folder.display()));
    }
    let keluarga = [
        (FontFamily::Proportional, dasar),
        (FontFamily::Monospace, ada(&["mono", "biasa", "arial", "simbol"])),
        (FontFamily::Name("tebal".into()), ada(&["tebal", "biasa", "arial", "simbol"])),
        (FontFamily::Name("ttd".into()), ada(&["ttd", "biasa", "arial", "simbol"])),
    ];
    f.families.extend(keluarga);
    ctx.set_fonts(f);
    Ok(())
}

pub fn terapkan(ctx: &egui::Context) -> Result<(), String> {
    pasang_huruf(ctx)?;
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        use egui::TextStyle::*;
        s.text_styles = [
            (Small, huruf(8.0)),
            (Body, huruf(9.0)),
            (Button, huruf(9.0)),
            (Heading, tebal(12.0)),
            (Monospace, FontId::monospace(12.0)),
        ]
        .into();
        s.interaction.selectable_labels = false;
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        s.spacing.interact_size.y = 26.0;
        s.spacing.menu_margin = egui::Margin::same(4);
        s.spacing.scroll.floating = false;
        s.spacing.scroll.bar_width = 8.0;
        s.spacing.scroll.foreground_color = false;
        let v = &mut s.visuals;
        v.panel_fill = BG;
        v.window_fill = BG;
        v.window_stroke = Stroke::new(1.0, GARIS_KUAT);
        v.window_corner_radius = 8.into();
        v.menu_corner_radius = 5.into();
        v.extreme_bg_color = FIELD;
        v.text_edit_bg_color = Some(FIELD);
        v.faint_bg_color = GANJIL;
        v.selection.bg_fill = PILIH;
        v.selection.stroke = Stroke::new(1.0, AKSEN);
        let atur = |w: &mut egui::style::WidgetVisuals, isi, garis, teks| {
            w.bg_fill = isi;
            w.weak_bg_fill = isi;
            w.bg_stroke = Stroke::new(1.0, garis);
            w.fg_stroke = Stroke::new(1.0, teks);
            w.corner_radius = 4.into();
            w.expansion = 0.0;
        };
        let k = &mut v.widgets;
        atur(&mut k.noninteractive, PANEL, GARIS, FG);
        atur(&mut k.inactive, FIELD, GARIS, FG);
        atur(&mut k.hovered, FIELD, GARIS_KUAT, FG);
        atur(&mut k.active, FIELD, AKSEN, FG);
        atur(&mut k.open, FIELD, AKSEN, FG);
        // gagang gulir & kotak centang
        (k.inactive.bg_fill, k.hovered.bg_fill, k.active.bg_fill) = (GARIS_KUAT, REDUP, REDUP);
    });
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Jenis {
    Utama,
    Garis,
    Teks,
}

pub struct Tombol<'a> {
    pub teks: &'a str,
    pub jenis: Jenis,
    pub pt: f32,
    pub pad: egui::Vec2,
    pub aktif: bool,
}

/// Tombol datar bersudut bulat dengan efek sorot
impl egui::Widget for Tombol<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let font = if self.jenis == Jenis::Utama { tebal(self.pt) } else { huruf(self.pt) };
        let g = ui.painter().layout_no_wrap(self.teks.into(), font, FG);
        let sense = if self.aktif { Sense::click() } else { Sense::hover() };
        let (r, resp) = ui.allocate_exact_size(g.size() + 2.0 * self.pad, sense);
        let info = || egui::WidgetInfo::labeled(egui::Role::Button, self.aktif, self.teks);
        resp.widget_info(info);
        let (sorot, tekan) = (self.aktif && resp.hovered(), resp.is_pointer_button_down_on());
        let bening = Color32::TRANSPARENT;
        let (isi, tepi, teks) = match self.jenis {
            Jenis::Utama if !self.aktif => (FIELD, FIELD, REDUP),
            Jenis::Utama if tekan => (AKSEN_TEKAN, AKSEN_TEKAN, Color32::WHITE),
            Jenis::Utama if sorot => (AKSEN_HOVER, AKSEN_HOVER, Color32::WHITE),
            Jenis::Utama => (AKSEN, AKSEN, Color32::WHITE),
            Jenis::Teks if sorot => (HOVER, HOVER, FG),
            Jenis::Teks => (bening, bening, if self.aktif { MUTED } else { REDUP }),
            Jenis::Garis if sorot => (HOVER, GARIS_KUAT, FG),
            Jenis::Garis => (bening, GARIS_KUAT, if self.aktif { FG } else { REDUP }),
        };
        ui.painter().rect(r, 5.0, isi, Stroke::new(1.0, tepi), StrokeKind::Inside);
        ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, teks);
        if self.aktif { resp.on_hover_cursor(egui::CursorIcon::PointingHand) } else { resp }
    }
}

pub fn tombol(ui: &mut Ui, teks: &str, jenis: Jenis, aktif: bool) -> bool {
    ui.add(Tombol { teks, jenis, pt: 9.0, pad: egui::vec2(12.0, 5.0), aktif }).clicked()
}
pub fn tombol_kecil(ui: &mut Ui, teks: &str) -> Response {
    ui.add(Tombol { teks, jenis: Jenis::Teks, pt: 8.0, pad: egui::vec2(6.0, 2.0), aktif: true })
}

pub fn label(ui: &mut Ui, teks: impl Into<String>, font: FontId, warna: Color32) -> Response {
    ui.label(egui::RichText::new(teks).font(font).color(warna))
}

/// Teks satu baris di titik tertentu; dipotong "…" kalau lebih lebar dari `maks`
pub fn tulis(ui: &Ui, r: Rect, rata: Align2, teks: &str, font: FontId, warna: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(teks.into(), font, warna);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width());
    let g = ui.painter().layout_job(job);
    let pos = rata.align_size_within_rect(g.size(), r).min;
    ui.painter().galley(pos, g, warna);
}

/// Bingkai kartu di `r`; hasil: bidang isi
pub fn bingkai(ui: &Ui, r: Rect, garis_atas: Option<Color32>) -> Rect {
    ui.painter().rect(r, 0.0, PANEL, Stroke::new(1.0, GARIS), StrokeKind::Inside);
    let mut isi = r.shrink2(egui::vec2(11.0, 9.0));
    if let Some(c) = garis_atas {
        let a = Rect::from_min_size(r.min + egui::vec2(1.0, 1.0), egui::vec2(r.width() - 2.0, 3.0));
        ui.painter().rect_filled(a, CornerRadius::ZERO, c);
        isi.min.y += 3.0;
    }
    isi
}

/// Kerjakan isi di dalam bidang tertentu (tidak menggeser tata letak induknya)
pub fn di<T>(ui: &mut Ui, id: impl std::hash::Hash + std::fmt::Debug, r: Rect, f: impl FnOnce(&mut Ui) -> T) -> T {
    let mut anak = ui.new_child(egui::UiBuilder::new().id_salt(egui::Id::unique(id)).max_rect(r));
    anak.set_clip_rect(ui.clip_rect().intersect(r.expand(2.0)));
    f(&mut anak)
}

/// Kartu berjudul; `kanan` = isi di ujung kanan judul
pub fn kartu(ui: &mut Ui, id: &str, r: Rect, judul: &str, kanan: &str, f: impl FnOnce(&mut Ui)) {
    let isi = bingkai(ui, r, None);
    let (kepala, badan) = isi.split_top_bottom_at_y(isi.top() + 20.0);
    tulis(ui, kepala, Align2::LEFT_TOP, judul, tebal(10.0), FG);
    tulis(ui, kepala, Align2::RIGHT_TOP, kanan, huruf(8.0), REDUP);
    let badan = Rect::from_min_max(badan.min + egui::vec2(0.0, 6.0), badan.max);
    di(ui, id, badan, f);
}
