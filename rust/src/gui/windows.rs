//! Panggilan Windows: warna bilah judul, ukuran layar, buka berkas / alamat web.
use egui::Color32;
use std::os::windows::process::CommandExt;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::UI::Shell::{SetCurrentProcessExplicitAppUserModelID, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNORMAL};

/// Bilah judul ikut warna tema (Windows 11: warna persis; Windows 10: mode gelap)
pub fn bilah_gelap(hwnd: isize, latar: Color32, teks: Color32) {
    if hwnd == 0 {
        return;
    }
    let warna = |c: Color32| u32::from_le_bytes([c.r(), c.g(), c.b(), 0]);
    let atur = |atribut: u32, nilai: u32| {
        // SAFETY: hwnd milik jendela yang masih ada; `nilai` 4 byte dan hidup selama panggilan.
        unsafe { DwmSetWindowAttribute(hwnd as _, atribut, (&raw const nilai).cast(), 4) }
    };
    if atur(20, 1) != 0 {
        atur(19, 1); // nomor lama untuk Windows 10 versi awal
    }
    atur(35, warna(latar));
    atur(36, warna(teks));
    atur(34, warna(latar));
}

/// Nama aplikasi untuk Windows, supaya ikon di taskbar memakai ikon aplikasi
pub fn kenalkan(nama: &str) {
    let w: Vec<u16> = nama.encode_utf16().chain([0]).collect();
    // SAFETY: `w` diakhiri NUL dan hidup selama panggilan. Gagal hanya memengaruhi pengelompokan taskbar.
    unsafe { SetCurrentProcessExplicitAppUserModelID(w.as_ptr()) };
}

/// Ukuran layar utama dalam satuan 96 dpi (dipanggil sebelum jendela dibuat)
pub fn layar() -> (f32, f32) {
    // SAFETY: fungsi tanpa pointer.
    unsafe { (GetSystemMetrics(SM_CXSCREEN) as f32, GetSystemMetrics(SM_CYSCREEN) as f32) }
}

/// Buka berkas, folder, atau alamat web dengan program bawaan
pub fn buka(apa: &str) -> Result<(), String> {
    let w: Vec<u16> = apa.encode_utf16().chain([0]).collect();
    let nol = std::ptr::null();
    // SAFETY: `w` diakhiri NUL dan hidup selama panggilan; argumen lain boleh nol menurut dokumentasi.
    let h = unsafe { ShellExecuteW(std::ptr::null_mut(), nol, w.as_ptr(), nol, nol, SW_SHOWNORMAL) };
    if h as isize > 32 {
        Ok(())
    } else {
        Err(format!("Tidak bisa membuka {apa} (kode {})", h as isize))
    }
}

/// Buka folder di Explorer dengan berkas ini terpilih
pub fn tampilkan(path: &str) -> Result<(), String> {
    let p = std::process::Command::new("explorer").raw_arg(format!("/select,\"{path}\"")).spawn();
    p.map(|_| ()).map_err(|e| e.to_string())
}
