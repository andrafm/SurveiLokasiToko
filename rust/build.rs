//! Memasang ikon dan keterangan versi pada exe.
fn main() {
    println!("cargo::rerun-if-changed=../assets/ikon.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../assets/ikon.ico")
        .set("ProductName", "Survei Lokasi Toko")
        .set("FileDescription", "Survei Lokasi Toko")
        .set("CompanyName", "AndraFM")
        .set("LegalCopyright", "(c) 2026 AndraFM")
        .set("OriginalFilename", "SurveiLokasiToko.exe");
    if let Err(e) = r.compile() {
        println!("cargo::warning=ikon/keterangan exe tidak terpasang: {e}");
    }
}
