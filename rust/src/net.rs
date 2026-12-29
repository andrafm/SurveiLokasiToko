//! HTTP (sambungan dipakai ulang, sertifikat Windows) + folder cache & pengaturan (port core/net.py).
#![cfg_attr(test, allow(dead_code, unused_imports, unused_variables))]
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const UA: &str = "SurveiLokasi/2.0 (aplikasi desktop survei lokasi toko)";
const BATAS_SAMBUNG: Duration = Duration::from_secs(4);

/// Beberapa server (mis. Dukcapil) punya 2 alamat IP dan salah satunya mati. Semua alamat dicoba
/// bersamaan sekali; yang menjawab paling dulu dipakai seterusnya.
fn alamat(netloc: &str) -> io::Result<Vec<SocketAddr>> {
    static INGAT: LazyLock<Mutex<HashMap<String, Vec<SocketAddr>>>> = LazyLock::new(Default::default);
    if let Some(v) = kunci(&INGAT).get(netloc) {
        return Ok(v.clone());
    }
    let mut v: Vec<SocketAddr> = netloc.to_socket_addrs()?.collect();
    if v.len() > 1 {
        let (kirim, terima) = mpsc::channel();
        for a in v.clone() {
            let kirim = kirim.clone();
            std::thread::spawn(move || {
                if TcpStream::connect_timeout(&a, BATAS_SAMBUNG).is_ok() {
                    let _ = kirim.send(a);
                }
            });
        }
        drop(kirim);
        match terima.recv() {
            Ok(cepat) => v.sort_by_key(|a| *a != cepat),
            Err(_) => return Ok(v), // semua gagal: jangan diingat
        }
    }
    kunci(&INGAT).insert(netloc.into(), v.clone());
    Ok(v)
}

/// Kunci mutex; thread lain yang panik tidak membuat aplikasi ikut mati
pub fn kunci<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn agen() -> Result<&'static ureq::Agent, String> {
    static AGEN: OnceLock<Result<ureq::Agent, String>> = OnceLock::new();
    AGEN.get_or_init(|| {
        let tls = native_tls::TlsConnector::new().map_err(|e| format!("TLS: {e}"))?;
        Ok(ureq::AgentBuilder::new()
            .tls_connector(std::sync::Arc::new(tls))
            .resolver(alamat)
            .timeout_connect(BATAS_SAMBUNG)
            .max_idle_connections(40)
            .max_idle_connections_per_host(8)
            .redirects(10)
            .user_agent(UA)
            .build())
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// `urllib.parse.quote_plus`
pub fn quote_plus(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

pub type Param<'a> = [(&'a str, String)];

fn sandikan(p: &Param) -> String {
    let v: Vec<String> = p.iter().map(|(k, v)| format!("{}={}", quote_plus(k), quote_plus(v))).collect();
    v.join("&")
}

/// Satu permintaan. -> (isi, url akhir sesudah pengalihan).
/// Lama tiap permintaan dicetak ke stderr kalau variabel lingkungan `SURVEI_LACAK` ada.
fn minta(url: &str, form: Option<&str>, detik: u64) -> Result<(Vec<u8>, String), String> {
    static LACAK: LazyLock<Option<Instant>> =
        LazyLock::new(|| std::env::var_os("SURVEI_LACAK").map(|_| Instant::now()));
    let Some(awal) = *LACAK else { return kirim(url, form, detik) };
    let t = Instant::now();
    let r = kirim(url, form, detik);
    let hasil = r.as_ref().map_or_else(|e| e.clone(), |x| format!("{} B", x.0.len()));
    let (a, b) = ((t - awal).as_secs_f32(), t.elapsed().as_secs_f32());
    eprintln!("[lacak] {a:6.1} +{b:5.2}  {hasil}  {}", url.chars().take(110).collect::<String>());
    r
}

fn kirim(url: &str, form: Option<&str>, detik: u64) -> Result<(Vec<u8>, String), String> {
    #[cfg(test)]
    return rekaman::jawab(url, form).map(|b| (b, url.to_string()));
    #[cfg(not(test))]
    {
        let a = agen()?;
        let r = match form {
            None => a.get(url).timeout(Duration::from_secs(detik)).call(),
            Some(b) => a
                .post(url)
                .timeout(Duration::from_secs(detik))
                .set("Content-Type", "application/x-www-form-urlencoded")
                .send_string(b),
        }
        .map_err(|e| match e {
            ureq::Error::Status(k, r) => format!("HTTP {k} {}", r.status_text()),
            ureq::Error::Transport(t) => t.message().map_or(t.kind().to_string(), String::from),
        })?;
        let akhir = r.get_url().to_string();
        let mut isi = Vec::new();
        r.into_reader().read_to_end(&mut isi).map_err(|e| e.to_string())?;
        Ok((isi, akhir))
    }
}

/// Server kadang menggantung satu sambungan sampai batas waktu habis. Kalau belum ada jawaban
/// setelah `SABAR`, permintaan yang sama dikirim sekali lagi; jawaban yang datang lebih dulu dipakai.
fn minta_sigap(url: &str, detik: u64) -> Result<(Vec<u8>, String), String> {
    const SABAR: Duration = Duration::from_secs(6);
    if cfg!(test) {
        return minta(url, None, detik);
    }
    let (kirim, terima) = mpsc::channel();
    let mulai = || {
        let (kirim, url) = (kirim.clone(), url.to_string());
        std::thread::spawn(move || {
            let _ = kirim.send(minta(&url, None, detik)); // gagal = jawaban lain sudah dipakai
        });
    };
    mulai();
    if let Ok(r) = terima.recv_timeout(SABAR) {
        return r;
    }
    mulai();
    let batal = |_| Err("permintaan terputus".to_string());
    let pertama = terima.recv().unwrap_or_else(batal);
    if pertama.is_ok() { pertama } else { terima.recv().unwrap_or_else(batal) }
}

pub fn ambil_bytes(url: &str, detik: u64) -> Result<Vec<u8>, String> {
    minta(url, None, detik).map(|x| x.0)
}

pub fn get(url: &str, p: &Param, detik: u64, ulang: u32) -> Result<(String, String), String> {
    let mut u = url.to_string();
    if !p.is_empty() {
        u.push(if u.contains('?') { '&' } else { '?' });
        u.push_str(&sandikan(p));
    }
    let mut galat = String::new();
    for i in 0..=ulang {
        match minta_sigap(&u, detik) {
            Ok((b, akhir)) => return Ok((String::from_utf8_lossy(&b).into_owned(), akhir)),
            Err(e) => galat = e,
        }
        if i < ulang {
            jeda(1.5 * f64::from(i + 1));
        }
    }
    Err(format!("Gagal mengakses {}: {galat}", url.split('?').next().unwrap_or(url)))
}

pub fn get_json(url: &str, p: &Param, detik: u64, ulang: u32) -> Result<Value, String> {
    let (t, _) = get(url, p, detik, ulang)?;
    serde_json::from_str(&t)
        .map_err(|_| format!("Respon bukan JSON dari {}", url.split('?').next().unwrap_or(url)))
}

pub fn post_form(url: &str, nama: &str, isi: &str, detik: u64) -> Result<String, String> {
    let b = sandikan(&[(nama, isi.to_string())]);
    minta(url, Some(&b), detik).map(|x| String::from_utf8_lossy(&x.0).into_owned())
}

pub fn jeda(detik: f64) {
    if !cfg!(test) {
        std::thread::sleep(Duration::from_secs_f64(detik));
    }
}

/// `time.time()`
pub fn waktu() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// Waktu lokal komputer
pub struct Waktu {
    pub tahun: u16,
    pub bulan: u16,
    pub hari: u16,
    pub jam: u16,
    pub menit: u16,
    pub detik: u16,
}
impl Waktu {
    pub fn tanggal_iso(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.tahun, self.bulan, self.hari)
    }
}
pub fn sekarang() -> Waktu {
    let mut t = windows_sys::Win32::Foundation::SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: `t` adalah struktur milik fungsi ini; Windows hanya mengisinya.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    Waktu { tahun: t.wYear, bulan: t.wMonth, hari: t.wDay, jam: t.wHour, menit: t.wMinute, detik: t.wSecond }
}

// ------------------------------------------------------------------ folder
fn bisa_ditulis(d: &Path) -> bool {
    let uji = d.join(".tulis");
    std::fs::create_dir_all(d).is_ok() && std::fs::write(&uji, "1").is_ok() && std::fs::remove_file(&uji).is_ok()
}

/// %LOCALAPPDATA%\SurveiLokasiToko, cadangan: di samping exe
fn data_dir() -> &'static Path {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let utama = std::env::var_os("LOCALAPPDATA")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("SurveiLokasiToko");
        if bisa_ditulis(&utama.join("cache")) {
            return utama;
        }
        let exe = std::env::current_exe().ok();
        let samping = exe.and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_default();
        if bisa_ditulis(&samping.join("cache")) { samping } else { utama }
    })
}

fn tulis_json(p: &Path, d: &Value) {
    // gagal menulis cache tidak boleh menggagalkan proses
    static NO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let no = NO.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = p.with_extension(format!("{}-{no}.tmp", std::process::id()));
    let ok = std::fs::write(&tmp, d.to_string()).and_then(|()| std::fs::rename(&tmp, p));
    if ok.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}
fn baca_json(p: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(p).ok()?).ok()
}

/// Isi cache, `None` kalau tidak ada / rusak / lebih tua dari `hari`
pub fn cache_read(nama: &str, hari: Option<f64>) -> Option<Value> {
    if cfg!(test) {
        return None;
    }
    let p = data_dir().join("cache").join(nama);
    if let Some(h) = hari {
        let umur = std::fs::metadata(&p).ok()?.modified().ok()?.elapsed().unwrap_or_default();
        if umur.as_secs_f64() > h * 86400.0 {
            return None;
        }
    }
    baca_json(&p)
}

pub fn cache_write(nama: &str, d: &Value) {
    if !cfg!(test) {
        tulis_json(&data_dir().join("cache").join(nama), d);
    }
}

const AWAL_PETA: &str = "osm_";
/// jawaban peta yang disimpan (0,3 MB per lokasi)
const MAKS_PETA: usize = 20;

/// Jawaban server peta yang pernah diunduh, paling lama `hari`
pub fn peta_baca(nama: &str, hari: u64) -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let p = data_dir().join("cache").join(format!("{AWAL_PETA}{nama}.gz"));
    let umur = std::fs::metadata(&p).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    if umur > Duration::from_secs(hari * 86400) {
        return None;
    }
    let mut s = String::new();
    flate2::read::GzDecoder::new(std::fs::File::open(p).ok()?).read_to_string(&mut s).ok()?;
    Some(s)
}

/// Simpan jawaban server peta; yang paling lama dibuang. Gagal menulis = lain kali diunduh lagi.
pub fn peta_simpan(nama: &str, isi: &str) {
    if cfg!(test) {
        return;
    }
    let d = data_dir().join("cache");
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let Ok(b) = z.write_all(isi.as_bytes()).and_then(|()| z.finish()) else { return };
    let tmp = d.join(format!("{AWAL_PETA}{nama}.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, b).and_then(|()| std::fs::rename(&tmp, d.join(format!("{AWAL_PETA}{nama}.gz")))).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    let ada = std::fs::read_dir(&d).into_iter().flatten().flatten().filter(|f| {
        let n = f.file_name().to_string_lossy().into_owned();
        n.starts_with(AWAL_PETA) && n.ends_with(".gz")
    });
    let mut v: Vec<_> = ada.filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
    v.sort();
    for (_, p) in &v[..v.len().saturating_sub(MAKS_PETA)] {
        let _ = std::fs::remove_file(p);
    }
}

pub fn baca_pengaturan(k: &str) -> Option<String> {
    baca_json(&data_dir().join("pengaturan.json"))?.get(k)?.as_str().map(String::from)
}

pub fn simpan_pengaturan(k: &str, v: &str) {
    let p = data_dir().join("pengaturan.json");
    let mut m = match baca_json(&p) {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    m.insert(k.into(), v.into());
    tulis_json(&p, &Value::Object(m));
}

/// Uji: jawaban server diambil dari rekaman Python (`rust/alat/rekam.py`), tanpa internet.
#[cfg(test)]
pub mod rekaman {
    use super::*;
    pub static ISI: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

    fn urai(q: &str) -> Vec<(String, String)> {
        q.split('&')
            .filter(|x| !x.is_empty())
            .map(|x| {
                let (k, v) = x.split_once('=').unwrap_or((x, ""));
                let u = |s: &str| crate::geo::unquote(&s.replace('+', " "));
                (u(k), u(v))
            })
            .collect()
    }
    pub fn jawab(url: &str, form: Option<&str>) -> Result<Vec<u8>, String> {
        let tanpa = url.split_once("://").map_or(url, |x| x.1);
        let (jalur, q) = tanpa.split_once('?').unwrap_or((tanpa, ""));
        let k = if jalur.ends_with("/interpreter") {
            format!("OVERPASS {}", urai(form.unwrap_or(""))[0].1)
        } else {
            let mut p = urai(q);
            p.sort();
            let p: Vec<String> = p.into_iter().map(|(k, v)| format!("{k}={v}")).collect();
            format!("{jalur}?{}", p.join("&"))
        };
        let m = kunci(&ISI);
        m.get(&k).map(|s| s.clone().into_bytes()).ok_or_else(|| {
            eprintln!("tidak ada di rekaman: {k}");
            "tidak ada di rekaman".to_string()
        })
    }
}
