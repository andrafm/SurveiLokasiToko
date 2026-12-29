//! Jendela Windows + putaran kejadian: masukan -> egui -> pelukis CPU -> layar.
use super::lukis::{Kanvas, Pelukis};
use super::{tema, windows, App, IKON, UKURAN};
use egui::ViewportId;
use egui_winit::winit::application::ApplicationHandler;
use egui_winit::winit::dpi::{LogicalPosition, LogicalSize};
use egui_winit::winit::event::WindowEvent;
use egui_winit::winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use egui_winit::winit::platform::windows::WindowAttributesExtWindows;
use egui_winit::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use egui_winit::winit::window::{Icon, Window, WindowId};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::{Duration, Instant};
use survei::{APP, VERSI};

type Galat = Box<dyn std::error::Error>;

struct Isi {
    jendela: Rc<Window>,
    layar: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    masukan: egui_winit::State,
    pelukis: Pelukis,
    app: App,
    tampil: bool,
}

#[derive(Default)]
struct Putaran {
    ctx: egui::Context,
    /// ukuran jendela & layar dalam satuan 96 dpi
    ukuran: (f32, f32),
    layar: (f32, f32),
    isi: Option<Isi>,
    /// waktu gambar berikutnya; `None` = menunggu kejadian
    kapan: Option<Instant>,
    /// gambar berikutnya paling cepat pada saat ini
    terakhir: Option<Instant>,
    galat: Option<Galat>,
}

impl Putaran {
    fn buat(&self, el: &ActiveEventLoop) -> Result<Isi, Galat> {
        let ((w, h), (lw, lh)) = (self.ukuran, self.layar);
        let ikon = image::load_from_memory(IKON)?.into_rgba8();
        let (iw, ih) = ikon.dimensions();
        let ikon = Icon::from_rgba(ikon.into_raw(), iw, ih)?;
        let a = Window::default_attributes()
            .with_title(format!("{APP} v{VERSI}"))
            .with_window_icon(Some(ikon.clone()))
            .with_taskbar_icon(Some(ikon))
            .with_inner_size(LogicalSize::new(w, h))
            .with_min_inner_size(LogicalSize::new(w, h))
            .with_position(LogicalPosition::new((lw - w) / 2.0, ((lh - h - 40.0) / 2.0 - 8.0).max(0.0)))
            .with_visible(false); // ditampilkan setelah gambar pertama siap, supaya tidak berkedip putih
        let jendela = Rc::new(el.create_window(a)?);
        if let RawWindowHandle::Win32(h) = jendela.window_handle()?.as_raw() {
            windows::bilah_gelap(h.hwnd.get(), tema::BG, tema::FG);
        }
        let layar = softbuffer::Surface::new(&softbuffer::Context::new(jendela.clone())?, jendela.clone())?;
        let skala = Some(jendela.scale_factor() as f32);
        let masukan = egui_winit::State::new(self.ctx.clone(), ViewportId::ROOT, &jendela, skala, None, Some(2048));
        let mut app = App::baru(&self.ctx)?;
        app.mulai();
        Ok(Isi { jendela, layar, masukan, pelukis: Pelukis::default(), app, tampil: false })
    }
}

impl Isi {
    /// Satu bingkai. -> kapan harus digambar lagi walau tidak ada kejadian
    fn gambar(&mut self, ctx: &egui::Context) -> Result<Duration, Galat> {
        let masukan = self.masukan.take_egui_input(&self.jendela);
        let mut h = ctx.run_ui(masukan, |ui| self.app.bingkai(ui, Some(&self.jendela)));
        self.masukan.handle_platform_output(&self.jendela, h.platform_output);
        self.pelukis.pasang(&h.textures_delta);
        let ppp = h.pixels_per_point;
        let ukuran = self.jendela.inner_size();
        if let (Some(w), Some(t)) = (NonZeroU32::new(ukuran.width), NonZeroU32::new(ukuran.height)) {
            self.layar.resize(w, t)?;
            let mut b = self.layar.buffer_mut()?;
            let (lebar, tinggi) = (w.get() as usize, t.get() as usize);
            self.pelukis.lukis(&mut Kanvas { isi: &mut b, lebar, tinggi }, ppp, &ctx.tessellate(h.shapes, ppp));
            b.present()?;
        }
        self.pelukis.lepas(&h.textures_delta);
        h.textures_delta.clear();
        if !self.tampil {
            self.jendela.set_visible(true);
            self.tampil = true;
        }
        Ok(h.viewport_output.get(&ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay))
    }
}

/// Kejadian buatan sendiri: egui minta digambar lagi (mis. ada kabar dari thread latar)
struct Ulang;

impl Putaran {
    fn gambar(&mut self, el: &ActiveEventLoop) {
        /// jarak paling rapat antar gambar (±60 per detik)
        const JEDA: Duration = Duration::from_millis(16);
        let Some(i) = &mut self.isi else { return };
        let kini = Instant::now();
        match i.gambar(&self.ctx) {
            Ok(jeda) => self.kapan = kini.checked_add(jeda.max(JEDA)),
            Err(e) => {
                self.galat = Some(e);
                el.exit();
            }
        }
        self.terakhir = Some(kini + JEDA);
    }

    /// Gambar secepatnya, tapi tidak lebih rapat dari JEDA
    fn segera(&mut self) {
        self.kapan = Some(self.terakhir.map_or_else(Instant::now, |t| t.max(Instant::now())));
    }
}

impl ApplicationHandler<Ulang> for Putaran {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.isi.is_some() {
            return;
        }
        match self.buat(el) {
            Ok(i) => self.isi = Some(i),
            Err(e) => {
                self.galat = Some(e);
                el.exit();
            }
        }
        self.gambar(el);
        self.segera();
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: Ulang) {
        self.segera();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        let Some(i) = &mut self.isi else { return };
        match e {
            WindowEvent::CloseRequested => el.exit(),
            // jendela ditarik ukurannya / tersingkap: Windows menunggu gambarnya saat itu juga
            WindowEvent::RedrawRequested => self.gambar(el),
            e => {
                if i.masukan.on_window_event(&i.jendela, &e).repaint {
                    self.segera();
                }
            }
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.kapan.is_some_and(|t| t <= Instant::now()) {
            self.gambar(el);
        }
        el.set_control_flow(self.kapan.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

pub fn buka() -> Result<(), String> {
    windows::kenalkan("SurveiLokasiToko.App");
    let layar = windows::layar();
    let ukuran = (UKURAN.0.min(layar.0 - 16.0), UKURAN.1.min(layar.1 - 72.0));
    let gagal = |e: String| format!("Jendela tidak bisa dibuka: {e}");
    let el = EventLoop::<Ulang>::with_user_event().build().map_err(|e| gagal(e.to_string()))?;
    let ctx = egui::Context::default();
    let kirim = el.create_proxy();
    ctx.set_request_repaint_callback(move |i| {
        if i.delay.is_zero() {
            let _ = kirim.send_event(Ulang); // gagal = jendela sudah ditutup
        }
    });
    let mut p = Putaran { ctx, ukuran, layar, ..Default::default() };
    el.run_app(&mut p).map_err(|e| gagal(e.to_string()))?;
    p.galat.map_or(Ok(()), |e| Err(gagal(e.to_string())))
}
