//! Padanan perilaku Python yang dipakai port: regex (`re`), `str.split/strip/splitlines`,
//! `difflib.SequenceMatcher`, dan teks yang diindeks per karakter (bukan per byte).
//!
//! Diambil dari proyek Lembar Sewa.

use fancy_regex::{Captures, Match, Regex, RegexBuilder};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{LazyLock, OnceLock};

// ------------------------------------------------------------------ regex
const KATA: &str = r"\p{L}\p{N}_";
const SPASI: &str = r"\s\x1c-\x1f";
/// Kelas yang sama untuk teks yang sudah lewat `wakili`. Tabel Unicode penuh tersalin ke tiap
/// `\b`, dan semua pola faktor bersama-sama memakan ±100 MB; yang ini hampir tidak ada.
const KATA_RINGAN: &str = r"0-9A-Za-z_\x{17F}\x{212A}\x{E9}";
const SPASI_RINGAN: &str = r"\t-\r\x1c-\x20\x{A0}";

/// Ganti tiap huruf non-ASCII dengan wakil sejenis (huruf/angka, spasi, lainnya). Hasil cocok
/// atau tidaknya tetap sama selama pola di kode hanya memuat ASCII tanpa rujukan balik.
/// U+017F dan U+212A dibiarkan: dengan `re.I` keduanya sama dengan `s` dan `k`.
fn wakili(s: &str) -> Cow<'_, str> {
    static HURUF: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\A[\p{L}\p{N}]\z").expect("pola tetap")); // INFALLIBLE
    if s.is_ascii() {
        return Cow::Borrowed(s);
    }
    let mut b = [0; 4];
    let ganti = |c: char| match c {
        '\0'..='\x7f' | '\u{17F}' | '\u{212A}' => c,
        c if py_spasi(c) => '\u{A0}',
        c if HURUF.is_match(c.encode_utf8(&mut b)).expect("regex") => '\u{E9}', // INFALLIBLE
        _ => '\u{2022}',
    };
    Cow::Owned(s.chars().map(ganti).collect())
}

/// Terjemahkan sintaks `re` Python (str) ke fancy-regex. `\w`, `\s`, `\b` di Python memakai
/// definisi sendiri (alnum Unicode + `_`; spasi termasuk 0x1c-0x1f) yang beda dari Rust.
fn terjemah(pola: &str, kata: &str, spasi: &str) -> String {
    let c: Vec<char> = pola.chars().collect();
    let (mut o, mut i, mut kelas) = (String::new(), 0, false);
    while i < c.len() {
        let ch = c[i];
        if ch == '\\' && i + 1 < c.len() {
            let n = c[i + 1];
            i += 2;
            match (n, kelas) {
                ('d', true) => o.push_str("0-9"),
                ('d', false) => o.push_str("[0-9]"),
                ('D', false) => o.push_str("[^0-9]"),
                ('w', true) => o.push_str(kata),
                ('w', false) => o.push_str(&format!("[{kata}]")),
                ('W', false) => o.push_str(&format!("[^{kata}]")),
                ('s', true) => o.push_str(spasi),
                ('s', false) => o.push_str(&format!(r"[{spasi}]")),
                ('S', false) => o.push_str(&format!(r"[^{spasi}]")),
                // teks ringan: batas kata bawaan sudah sama, dan satu pola cukup satu regex
                ('b' | 'B', false) if kata == KATA_RINGAN => o.extend(['\\', n]),
                ('b', false) => o.push_str(&format!(
                    "(?:(?<=[{kata}])(?![{kata}])|(?<![{kata}])(?=[{kata}]))"
                )),
                ('B', false) => o.push_str(&format!(
                    "(?:(?<=[{kata}])(?=[{kata}])|(?<![{kata}])(?![{kata}]))"
                )),
                ('W' | 'S' | 'B', true) => {
                    panic!("pola tidak didukung di dalam kelas: \\{n} di {pola}")
                }
                ('b', true) => o.push_str(r"\x08"),
                _ => {
                    o.push('\\');
                    o.push(n);
                }
            }
            continue;
        }
        if ch == '[' && !kelas {
            kelas = true;
        } else if ch == ']' && kelas {
            kelas = false;
        }
        o.push(ch);
        i += 1;
    }
    o
}

/// Pola dikompilasi saat pertama dipakai: `ringan` untuk hampir semua teks, `penuh` hanya bila
/// posisi kecocokan dalam teks non-ASCII diperlukan.
pub struct Re {
    pola: String,
    awalan: &'static str,
    akhiran: &'static str,
    ringan: OnceLock<Regex>,
    penuh: OnceLock<Regex>,
}

impl Re {
    fn bangun(pola: &str, awalan: &'static str, akhiran: &'static str) -> Re {
        let (ringan, penuh) = Default::default();
        Re { pola: pola.into(), awalan, akhiran, ringan, penuh }
    }
    fn kompilasi(&self, kata: &str, spasi: &str) -> Regex {
        let pola = format!("{}{}{}", self.awalan, terjemah(&self.pola, kata, spasi), self.akhiran);
        // INFALLIBLE: pola ditulis di kode; yang salah ketahuan di tes pertama, bukan di data.
        RegexBuilder::new(&pola)
            .backtrack_limit(usize::MAX)
            .build()
            .unwrap_or_else(|e| panic!("pola regex salah: {pola}: {e}"))
    }
    fn ringan(&self) -> &Regex {
        self.ringan.get_or_init(|| self.kompilasi(KATA_RINGAN, SPASI_RINGAN))
    }
    fn penuh(&self) -> &Regex {
        self.penuh.get_or_init(|| self.kompilasi(KATA, SPASI))
    }
    /// Regex yang posisinya berlaku di `s` apa adanya
    fn untuk(&self, s: &str) -> &Regex {
        if s.is_ascii() { self.ringan() } else { self.penuh() }
    }
    pub fn new(p: &str) -> Re {
        Re::bangun(p, "", "")
    }
    /// `re.I`
    pub fn new_i(p: &str) -> Re {
        Re::bangun(p, "(?i)", "")
    }
    /// `re.fullmatch`
    pub fn full(p: &str) -> Re {
        Re::bangun(p, r"\A(?:", r")\z")
    }
    pub fn full_i(p: &str) -> Re {
        Re::bangun(p, r"(?i)\A(?:", r")\z")
    }
    /// `re.match` (terikat di awal teks)
    pub fn awal(p: &str, abaikan_besar: bool) -> Re {
        Re::bangun(p, if abaikan_besar { r"(?i)\A(?:" } else { r"\A(?:" }, ")")
    }

    pub fn is_match(&self, s: &str) -> bool {
        // INFALLIBLE: batas backtrack dibuat tak terhingga.
        let cocok = self.ringan().is_match(&wakili(s)).expect("regex");
        #[cfg(test)]
        assert_eq!(cocok, self.penuh().is_match(s).expect("regex"), "{} pada {s:?}", self.pola);
        cocok
    }
    pub fn find<'t>(&self, s: &'t str) -> Option<Match<'t>> {
        self.untuk(s).find(s).expect("regex")
    }
    pub fn captures<'t>(&self, s: &'t str) -> Option<Captures<'t>> {
        self.untuk(s).captures(s).expect("regex")
    }
    pub fn find_all<'t>(&self, s: &'t str) -> Vec<Match<'t>> {
        self.untuk(s).find_iter(s).map(|m| m.expect("regex")).collect()
    }
    pub fn captures_all<'t>(&self, s: &'t str) -> Vec<Captures<'t>> {
        self.untuk(s).captures_iter(s).map(|m| m.expect("regex")).collect()
    }
    /// `re.sub(pola, ganti, s)` dengan penggantian tetap (tanpa `$`).
    pub fn sub(&self, s: &str, ganti: &str) -> String {
        self.sub_fn(s, |_| ganti.to_string())
    }
    pub fn sub_fn(&self, s: &str, mut f: impl FnMut(&Captures) -> String) -> String {
        let mut hasil = String::new();
        let mut akhir = 0;
        for c in self.captures_all(s) {
            let m = c.get(0).expect("grup 0 selalu ada"); // INFALLIBLE: grup 0 = seluruh kecocokan
            hasil.push_str(&s[akhir..m.start()]);
            hasil.push_str(&f(&c));
            akhir = m.end();
        }
        hasil.push_str(&s[akhir..]);
        hasil
    }
}

/// `str.isupper()`
pub fn py_isupper(s: &str) -> bool {
    s.chars().any(|c| c.is_uppercase()) && !s.chars().any(|c| c.is_lowercase())
}

/// `str.title()`: huruf pertama tiap kata kapital, sisanya kecil (apostrof memulai kata baru).
pub fn py_title(s: &str) -> String {
    let mut hasil = String::new();
    let mut sebelum_huruf = false;
    for c in s.chars() {
        if sebelum_huruf {
            hasil.extend(c.to_lowercase());
        } else {
            hasil.extend(c.to_uppercase());
        }
        sebelum_huruf = c.is_uppercase() || c.is_lowercase();
    }
    hasil
}

// ------------------------------------------------------------------ str Python
/// `str.isspace` untuk satu karakter.
pub fn py_spasi(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}
pub fn py_split(s: &str) -> Vec<&str> {
    s.split(py_spasi).filter(|x| !x.is_empty()).collect()
}
pub fn py_strip(s: &str) -> &str {
    s.trim_matches(py_spasi)
}
pub fn py_strip_chars<'a>(s: &'a str, daftar: &str) -> &'a str {
    s.trim_matches(|c| daftar.contains(c))
}
// ------------------------------------------------------------------ difflib
fn cocok_terpanjang(
    a: &[char],
    b2j: &HashMap<char, Vec<usize>>,
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
) -> (usize, usize, usize) {
    let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
    let mut j2len: HashMap<usize, usize> = HashMap::new();
    for (i, ch) in a.iter().enumerate().take(ahi).skip(alo) {
        let mut baru: HashMap<usize, usize> = HashMap::new();
        if let Some(js) = b2j.get(ch) {
            for &j in js {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let k = if j > 0 {
                    j2len.get(&(j - 1)).copied().unwrap_or(0)
                } else {
                    0
                } + 1;
                baru.insert(j, k);
                if k > bestsize {
                    besti = i + 1 - k;
                    bestj = j + 1 - k;
                    bestsize = k;
                }
            }
        }
        j2len = baru;
    }
    (besti, bestj, bestsize)
}

fn jumlah_cocok(
    a: &[char],
    b2j: &HashMap<char, Vec<usize>>,
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
) -> usize {
    let (i, j, k) = cocok_terpanjang(a, b2j, alo, ahi, blo, bhi);
    if k == 0 {
        return 0;
    }
    let mut n = k;
    if alo < i && blo < j {
        n += jumlah_cocok(a, b2j, alo, i, blo, j);
    }
    if i + k < ahi && j + k < bhi {
        n += jumlah_cocok(a, b2j, i + k, ahi, j + k, bhi);
    }
    n
}

/// `difflib.SequenceMatcher(None, a, b).ratio()`. Tanpa "autojunk" (hanya berlaku untuk len(b) >= 200;
/// yang dipanggil di sini kata dan kunci baris pendek).
pub fn rasio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let total = a.len() + b.len();
    if total == 0 {
        return 1.0;
    }
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, &c) in b.iter().enumerate() {
        b2j.entry(c).or_default().push(j);
    }
    2.0 * jumlah_cocok(&a, &b2j, 0, a.len(), 0, b.len()) as f64 / total as f64
}


/// `str.islower()`
pub fn py_islower(s: &str) -> bool {
    s.chars().any(|c| c.is_lowercase()) && !s.chars().any(|c| c.is_uppercase())
}
/// `str.capitalize()`
pub fn py_capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(a) => a.to_uppercase().chain(c.flat_map(char::to_lowercase)).collect(),
        None => String::new(),
    }
}
/// `re.escape` (hanya tanda khusus regex)
pub fn lolos(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        if r"\.+*?()|[]{}^$#&-~".contains(c) {
            o.push('\\');
        }
        o.push(c);
    }
    o
}
/// `str(float)` / `repr(float)`
pub fn py_float(x: f64) -> String {
    let a = x.abs();
    if a != 0.0 && !(1e-4..1e16).contains(&a) {
        let s = format!("{x:e}");
        let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
        let e: i32 = e.parse().unwrap_or(0);
        return format!("{m}e{}{:02}", if e < 0 { '-' } else { '+' }, e.abs());
    }
    let s = format!("{x}");
    if s.contains('.') { s } else { s + ".0" }
}

/// `set` Python berisi bilangan bulat tak negatif: urutan iterasinya mengikuti tabel hash CPython 3.10.
/// Dipakai karena urutan itu ikut menentukan hasil saat jumlah bangunan dua ruas sama.
#[derive(Clone)]
pub struct SetInt {
    tabel: Vec<Option<usize>>,
    isi: usize,
}
impl Default for SetInt {
    fn default() -> Self {
        SetInt { tabel: vec![None; 8], isi: 0 }
    }
}
impl SetInt {
    /// -> tempat kosong, atau None kalau sudah ada
    fn cari(tabel: &[Option<usize>], k: usize) -> Option<usize> {
        let mask = tabel.len() - 1;
        let (mut i, mut perturb) = (k & mask, k);
        loop {
            let n = if i + 9 <= mask { 9 } else { 0 };
            for (j, s) in tabel.iter().enumerate().skip(i).take(n + 1) {
                match s {
                    None => return Some(j),
                    Some(x) if *x == k => return None,
                    _ => {}
                }
            }
            perturb >>= 5;
            i = (i * 5 + 1 + perturb) & mask;
        }
    }
    pub fn add(&mut self, k: usize) {
        let Some(j) = Self::cari(&self.tabel, k) else { return };
        self.tabel[j] = Some(k);
        self.isi += 1;
        if self.isi * 5 >= (self.tabel.len() - 1) * 3 {
            let min = if self.isi > 50000 { self.isi * 2 } else { self.isi * 4 };
            let mut n = 8;
            while n <= min {
                n <<= 1;
            }
            let mut baru = vec![None; n];
            for x in self.iter() {
                if let Some(j) = Self::cari(&baru, x) {
                    baru[j] = Some(x);
                }
            }
            self.tabel = baru;
        }
    }
    pub fn contains(&self, k: usize) -> bool {
        Self::cari(&self.tabel, k).is_none()
    }
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.tabel.iter().flatten().copied()
    }
}

#[cfg(test)]
mod tes {
    use super::*;

    #[test]
    fn set_int_seperti_cpython() {
        // list({...}) di Python 3.10 dengan urutan masuk yang sama
        let uji: [(&[usize], &[usize]); 2] = include!("../uji/set_int.in");
        for (masuk, keluar) in uji {
            let mut s = SetInt::default();
            masuk.iter().for_each(|&k| s.add(k));
            assert_eq!(s.iter().collect::<Vec<_>>(), keluar);
        }
    }

    #[test]
    fn teks_python() {
        assert_eq!(py_float(112.0), "112.0");
        assert_eq!(py_float(-7.2575), "-7.2575");
        assert_eq!(py_float(0.00001), "1e-05");
        assert_eq!(py_capitalize("kH"), "Kh");
        assert_eq!(rasio("abcd", "bcde"), 0.75);
        assert!(Re::new(&lolos("a.b-c")).is_match("xa.b-c"));
    }

    /// Semua karakter Unicode: `is_match` sendiri membandingkan regex ringan dengan yang penuh
    #[test]
    fn regex_ringan_sama_dengan_penuh() {
        let pola = [r"\w", r"\W", r"\s", r"\S", r"a\bb|\bx", r"a\B.", "[a-z]", "[^a-z ]", "k|s", r"[\w.-]\s*$", r"\d"];
        for r in pola.iter().flat_map(|p| [Re::new(p), Re::new_i(p)]) {
            // U+0345: regex penuh ber-`(?i)` menganggapnya huruf, Python dan yang ringan tidak
            for c in ('\0'..=char::MAX).filter(|&c| c != '\u{345}') {
                r.is_match(c.encode_utf8(&mut [0; 4]));
                if (c as u32) < 0x3000 {
                    r.is_match(&format!("a{c}x"));
                }
            }
        }
    }
}
