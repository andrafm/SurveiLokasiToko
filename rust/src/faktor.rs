//! Klasifikasi tempat usaha sekitar toko menjadi butir FAKTOR/MARKET PENDUKUNG.
//! Port core/faktor.py (aturan keputusan pengguna dijelaskan di sana); polanya di pola_faktor.rs.
use crate::esri::{self, Tempat};
use crate::geo::dist_m;
use crate::pola_faktor::*;
use crate::pycompat::{lolos, py_capitalize, py_islower, py_isupper, py_split, py_strip_chars, py_title, rasio, Re};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};

pub type Butir = (&'static str, &'static str, &'static str);
/// (kode, judul grup, [(kunci, label formulir, label tampilan)])
pub const STRUKTUR: [(&str, &str, &[Butir]); 3] = [
    (
        "VII.II",
        "Pusat Otomotif",
        &[
            ("bengkel_trad", "a. Bengkel Tradisional", "Bengkel Tradisional"),
            ("bengkel_resmi", "b. Bengkel Resmi", "Bengkel Resmi"),
            ("aksesoris", "c. Toko aksesoris motor", "Toko Aksesoris Motor"),
            ("spbu", "d. SPBU", "SPBU"),
        ],
    ),
    ("VII.III", "Kawasan PaGu", &[("pabrik", "a. Pabrik", "Pabrik"), ("gudang", "b. Gudang", "Gudang")]),
    (
        "VII.IV",
        "Keramaian Niaga",
        &[
            ("minimarket", "a. Minimarket", "Minimarket"),
            ("bank", "b. Bank", "Bank"),
            ("pemerintahan", "c. Pusat Pemerintahan", "Pusat Pemerintahan"),
            ("sekolah", "d. Universitas/Sekolah SMA", "Sekolah / Universitas"),
            ("perkantoran", "e. Perkantoran", "Perkantoran"),
        ],
    ),
];
pub const MAKS_PER_BUTIR: usize = 6;

/// kunci butir -> daftar nama
pub type Hasil = BTreeMap<&'static str, Vec<String>>;

fn norm(s: &str) -> String {
    let s = s.to_lowercase();
    s.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

fn rapikan(nm: &str) -> String {
    let s = re!(r"\s+").sub(nm, " ");
    let s = py_strip_chars(&s, " -,.");
    if !py_isupper(s) && !py_islower(s) {
        return s.to_string();
    }
    let kata = py_split(s).into_iter().map(|w| {
        let kecil = w.to_lowercase();
        if py_isupper(w) && w.chars().count() <= 4 {
            w.to_string()
        } else if matches!(kecil.as_str(), "dan" | "di" | "ke") {
            kecil
        } else {
            py_capitalize(w)
        }
    });
    kata.collect::<Vec<_>>().join(" ")
}

/// 'Jalan Raya Bugis No 3' -> 'Bugis'; gang / kosong -> ''
fn inti_jalan(jl: &str) -> String {
    let jl = re_i!(r"^(jalan|jln\.?|jl\.?)\s+").sub(crate::pycompat::py_strip(jl), "");
    let jl = re_i!(r"^(raya|ry\.?)\s+").sub(&jl, "");
    let jl = re_i!(r"\b(no\.?|nomor|gang|gg\.?|rt|rw)\b.*$").sub(&jl, "");
    let jl = re_i!(r"\s+\d+[a-z]?$").sub(py_strip_chars(&jl, " ,.-"), "");
    if re_i!(r"(tol|lingkungan|tanpa nama|unnamed)").is_match(&jl) || jl.chars().count() > 28 {
        return String::new();
    }
    jl
}

fn nama_kota(k: &str) -> String {
    re_i!(r"^(kabupaten|kab\.?|kota)\s+").sub(crate::pycompat::py_strip(k), "")
}

fn tag<'a>(p: &'a Tempat, k: &str) -> &'a str {
    p.tags.get(k).map_or("", |s| s)
}

/// [jalan, desa, kota]: dari data Esri, tag OSM, kalau kosong dari reverse geocode
fn alamat(p: &Tempat) -> [String; 3] {
    if !p.desa.is_empty() || !p.jalan.is_empty() {
        return [p.jalan.clone(), p.desa.clone(), p.kota.clone()];
    }
    let (jl, desa) = (tag(p, "addr:street"), tag(p, "addr:village"));
    if !jl.is_empty() || !desa.is_empty() {
        let desa = if desa.is_empty() { tag(p, "addr:suburb") } else { desa };
        return [jl.into(), desa.into(), tag(p, "addr:city").into()];
    }
    esri::alamat(p.lat, p.lon)
}

/// Isi pertama yang tidak kosong
fn atau(a: String, b: impl FnOnce() -> String) -> String {
    if a.is_empty() { b() } else { a }
}

fn gabung(bagian: &[&str]) -> String {
    let v: Vec<&str> = bagian.iter().copied().filter(|x| !x.is_empty()).collect();
    rapikan(&v.join(" "))
}

// ---------------------------------------------------------------- nama per kategori
/// -> (nama, nomor SPBU)
fn nama_spbu(p: &Tempat) -> (String, String) {
    let nm = &p.name;
    let di_nama = NO_SPBU.captures(nm);
    let sisa = di_nama.as_ref().and_then(|m| m.get(0)).map_or(nm.as_str(), |m| &nm[m.end()..]);
    let nomor = di_nama
        .or_else(|| NO_SPBU.captures(tag(p, "ref")))
        .map_or(String::new(), |m| format!("{}.{}.{}", &m[1], &m[2], &m[3]));
    let [jalan, desa, kota] = alamat(p);
    let kota = nama_kota(&kota);
    let mut t = re_i!(r"\b(spbu|pertamina|gas station|coco|codo|dodo|tac|pt|persero|patra niaga)\b").sub(sisa, "");
    if !kota.is_empty() {
        t = Re::new_i(&format!(r"\b{}\b", lolos(&kota))).sub(&t, "");
    }
    let t = re!(r"\s+").sub(&t, " ");
    let mut t = py_strip_chars(&t, " -,.()").to_string();
    if t.chars().count() < 3 {
        t = atau(desa, || atau(inti_jalan(&jalan), || kota));
    }
    (gabung(&["SPBU Pertamina", &nomor, &t]), nomor)
}

/// 'Alfamart' -> 'Alfamart Bugis Malang'. Nama yang sudah memuat cabang dibiarkan.
fn nama_cabang(p: &Tempat, merek: &str, hapus: &[Re]) -> String {
    let nm = rapikan(&p.name);
    let mut sisa = re_i!(r"\b(minimarket|mini market|toko|store)\b").sub(&nm, "");
    for h in hapus {
        sisa = h.sub(&sisa, "");
    }
    if sisa.to_lowercase().chars().filter(char::is_ascii_lowercase).count() >= 3 {
        return if py_islower(&nm) { py_title(&nm) } else { nm };
    }
    let [jalan, desa, kota] = alamat(p);
    let lok = atau(inti_jalan(&jalan), || desa);
    let kota = nama_kota(&kota);
    let kota = if norm(&lok).contains(&norm(&kota)) { "" } else { &kota };
    gabung(&[merek, &lok, kota])
}

/// Nama hanya merek ("Honda") -> beri lokasi supaya jelas
fn nama_resmi(p: &Tempat, nama: &str) -> String {
    let nm = rapikan(nama);
    if py_split(&nm).len() >= 2 && !GENERIK.is_match(&nm) {
        return nm;
    }
    let [jalan, desa, _] = alamat(p);
    let lok = atau(inti_jalan(&jalan), || desa);
    if lok.is_empty() { nm } else { rapikan(&format!("{nm} {lok}")) }
}

// ---------------------------------------------------------------- klasifikasi
/// Tentukan satu kategori untuk satu tempat
fn kategori(p: &Tempat) -> Option<&'static str> {
    let (nm, t) = (p.name.as_str(), p.tipe.to_lowercase());
    let t = t.as_str();
    let (am, shop, office) = (tag(p, "amenity"), tag(p, "shop"), tag(p, "office"));

    // SPBU Pertamina
    if t == "gas station" || am == "fuel" || re_i!(r"\b(spbu|pertamina)\b").is_match(nm) {
        if SPBU_BUKAN.is_match(nm) || re_i!(r"nitrogen|auto maintenance").is_match(&format!("{nm} {t}")) {
            return None;
        }
        let merek = format!("{} {}", tag(p, "brand"), tag(p, "operator")).to_lowercase();
        if re!(r"(shell|vivo|\bbp\b|akr|exxon|mobil)").is_match(&merek) {
            return None;
        }
        let ya = re_i!(r"(spbu|pertamina)").is_match(&format!("{nm} {merek}")) || NO_SPBU.is_match(nm);
        return ya.then_some("spbu");
    }

    // minimarket
    if MINIMARKET.is_match(nm)
        && !BENGKEL_MOTOR.is_match(nm)
        && !re_i!(r"(koperasi|\bkop\b|\bksp\b)").is_match(nm)
    {
        return Some("minimarket");
    }
    if matches!(t, "convenience store" | "supermarket" | "grocery")
        || matches!(shop, "convenience" | "supermarket")
    {
        return None; // toko kelontong biasa tidak dihitung
    }

    // bank besar
    if t == "bank" || am == "bank" || re_i!(r"\bbank\b").is_match(nm) || BANK_BESAR.is_match(nm) {
        if BANK_BUKAN.is_match(nm) || am == "atm" {
            let kantor = re_i!(r"(\bbpr\b|perkreditan|pegadaian|finance|asuransi|mandiri utama)").is_match(nm)
                && !re_i!(r"(koperasi|\bksp\b|\bkud\b|\bbmt\b|\batm\b|agen)").is_match(nm);
            return kantor.then_some("perkantoran");
        }
        return BANK_BESAR.is_match(nm).then_some("bank");
    }

    // otomotif (motor saja)
    let motor = || re_i!(r"motor").is_match(nm);
    let oto = matches!(
        t,
        "auto maintenance" | "motorcycle shop" | "auto dealership" | "auto parts" | "tire store" | "automotive"
    ) || matches!(
        shop,
        "motorcycle" | "motorcycle_repair" | "motorcycle_parts" | "car_repair" | "car_parts" | "car" | "tyres"
    ) || re_i!(r"\b(bengkel|ahass|sparepart|spare part|onderdil|variasi motor)\b").is_match(nm);
    if oto {
        if MOBIL.is_match(nm)
            || (matches!(shop, "car" | "car_repair" | "car_parts") && !motor())
            || BUKAN_OTO.is_match(nm)
        {
            return None;
        }
        if MERK_MOTOR.is_match(nm)
            && (BENGKEL_RESMI_KATA.is_match(nm)
                || matches!(t, "auto dealership" | "motorcycle shop")
                || shop == "motorcycle")
        {
            return Some("bengkel_resmi");
        }
        if AKSESORIS.is_match(nm) || shop == "motorcycle_parts" {
            return Some("aksesoris");
        }
        let motorish =
            t == "motorcycle shop" || matches!(shop, "motorcycle" | "motorcycle_repair") || motor();
        let dealer = re_i!(r"(dealer|showroom|sorum|kredit|leasing)");
        return (motorish && !dealer.is_match(nm)).then_some("bengkel_trad");
    }

    // pabrik / gudang: tipe Esri sering salah (warung, toko buah) -> nama harus mendukung
    let badan = || re_i!(r"^\s*(pt|cv|ud)\b").is_match(nm);
    let gedung = tag(p, "building");
    let pabrik = matches!(t, "factory" | "industrial zone")
        || tag(p, "man_made") == "works"
        || tag(p, "landuse") == "industrial"
        || matches!(gedung, "industrial" | "factory");
    if PABRIK.is_match(nm) || (pabrik && badan()) {
        return Some("pabrik");
    }
    let gudang = t == "warehouse" || gedung == "warehouse" || tag(p, "industrial") == "warehouse";
    if GUDANG.is_match(nm) || (gudang && badan()) {
        return Some("gudang");
    }

    // pemerintahan
    let pemerintah = PEMERINTAH.is_match(nm)
        || matches!(am, "townhall" | "police" | "courthouse")
        || office == "government";
    if pemerintah && !PEMERINTAH_BUKAN.is_match(nm) {
        return Some("pemerintahan");
    }

    // sekolah
    let sekolah = |x: &str| matches!(x, "school" | "college" | "university");
    let typ = sekolah(t) || sekolah(am);
    if SEKOLAH_KUAT_RE.is_match(nm) || (typ && SEKOLAH.is_match(nm)) {
        return (!SEKOLAH_BUKAN.is_match(nm)).then_some("sekolah");
    }
    if typ || KANTOR_BUKAN.is_match(nm) {
        return None;
    }

    // perkantoran
    (EKSPEDISI.is_match(nm) || KANTOR.is_match(nm)).then_some("perkantoran")
}

fn prioritas(k: &str, nm: &str) -> usize {
    match k {
        "sekolah" => [
            re_i!(r"(universitas|univ\b|institut|sekolah tinggi|politeknik|poltek|akademi|\bst[a-z]{2,3}\b|\buin\b)"),
            re_i!(r"(\bsma|\bsmk|madrasah aliyah|\bman\b|\bma\b|\bslta)"),
            re_i!(r"(pondok|ponpes|pesantren|\bpp\b)"),
            re_i!(r"(\bsmp|\bmts|tsanawiyah)"),
        ]
        .iter()
        .position(|r| r.is_match(nm))
        .unwrap_or(4),
        "pemerintahan" => [
            re_i!(r"^\s*(kantor (kecamatan|camat|kelurahan|lurah|desa|kepala desa|bupati|wali ?kota)|balai desa|kecamatan|kelurahan|pemkab|pemkot|pendopo)"),
            re_i!(r"(polsek|polres|koramil|kodim|samsat|pajak|kpp|kua|urusan agama|pengadilan)"),
        ]
        .iter()
        .position(|r| r.is_match(nm))
        .unwrap_or(2),
        "perkantoran" => usize::from(!EKSPEDISI.is_match(nm)),
        _ => 0,
    }
}

fn angka(s: &str) -> Vec<&str> {
    re!(r"\d+").find_all(s).iter().map(|m| m.as_str()).collect()
}

struct Dipakai {
    k: &'static str,
    norm: String,
    lat: f64,
    lon: f64,
    label: String,
}

fn ganti<'a>(s: &'a str, daftar: &[(Re, &str)]) -> Cow<'a, str> {
    daftar.iter().fold(Cow::Borrowed(s), |s, (pola, g)| Cow::Owned(pola.sub(&s, g)))
}

/// Butir -> 0-6 nama, terdekat / terpenting dulu
pub fn kelompokkan<'a>(tempat: impl IntoIterator<Item = &'a Tempat>, radius: f64) -> Hasil {
    let mut hasil: BTreeMap<&'static str, Vec<(String, f64)>> =
        STRUKTUR.iter().flat_map(|g| g.2).map(|b| (b.0, vec![])).collect();
    let mut dipakai: Vec<Dipakai> = vec![];
    let mut nomor_spbu = HashSet::new();
    let mut urut: Vec<&Tempat> = tempat.into_iter().filter(|p| p.dist <= radius).collect();
    urut.sort_by(|a, b| a.dist.total_cmp(&b.dist));
    for p in urut {
        let nm = crate::pycompat::py_strip(&p.name);
        const UMUM: [&str; 6] = ["toko", "warung", "rumah", "kantor", "sekolah", "bengkel"];
        if nm.chars().count() < 3 || UMUM.contains(&nm.to_lowercase().as_str()) {
            continue;
        }
        let Some(k) = kategori(p) else { continue };
        let mut n = norm(nm);
        let dekat = |maks: f64, f: &dyn Fn(&Dipakai) -> bool| {
            dipakai.iter().any(|u| u.k == k && f(u) && dist_m(p.lat, p.lon, u.lat, u.lon) < maks)
        };
        // duplikat: nama sama/mirip & kategori sama dalam 150 m (OSM + Esri, beberapa kata kunci)
        let mirip = |u: &Dipakai| {
            u.norm == n
                || (u.norm.len().min(n.len()) >= 5 && (n.contains(&u.norm) || u.norm.contains(&n)))
        };
        if dekat(150.0, &mirip) || hasil[k].len() >= MAKS_PER_BUTIR * 3 {
            continue;
        }
        let label = match k {
            "spbu" => {
                let (label, nomor) = nama_spbu(p);
                if nomor.is_empty() {
                    if dekat(250.0, &|_| true) {
                        continue;
                    }
                } else if !nomor_spbu.insert(nomor) {
                    continue;
                }
                label
            }
            "minimarket" => {
                let kecil = nm.to_lowercase();
                match MEREK_MINI.iter().find(|m| kecil.contains(m.0)) {
                    Some(m) => nama_cabang(p, m.1, &MEREK_MINI_HAPUS),
                    None => rapikan(nm),
                }
            }
            "bengkel_resmi" => nama_resmi(p, &p.name),
            "bank" => match MEREK_BANK.iter().find(|m| m.0.is_match(nm)) {
                Some((_, merek)) => {
                    if dekat(150.0, &|u| u.norm == *merek) {
                        continue; // bank yang sama dari sumber lain
                    }
                    n = merek.to_string();
                    nama_cabang(p, merek, &MEREK_BANK_HAPUS)
                }
                None => rapikan(nm),
            },
            "pemerintahan" => nama_resmi(p, &ganti(&rapikan(nm), &INGGRIS)),
            "sekolah" => {
                ganti(&rapikan(nm.split(',').next().unwrap_or("")), &SINGKATAN_SEKOLAH).into_owned()
            }
            "perkantoran" => {
                let s = re!(r"\s+\d+$").sub(&rapikan(nm), "");
                nama_resmi(p, &re_i!(r"^pos indonesia\b").sub(&s, "Kantor Pos"))
            }
            _ => rapikan(nm),
        };
        // label sama (mis. "Village Office X" = "Kantor Desa X") dalam 300 m -> satu saja
        let nl = norm(&label);
        if dekat(300.0, &|u| u.label == nl) {
            continue;
        }
        dipakai.push(Dipakai { k, norm: n, lat: p.lat, lon: p.lon, label: nl });
        if let Some(h) = hasil.get_mut(k) {
            h.push((label, p.dist));
        }
    }
    hasil.into_iter().map(|(k, v)| (k, pilih(k, v))).collect()
}

fn pilih(k: &str, mut lst: Vec<(String, f64)>) -> Vec<String> {
    lst.sort_by(|a, b| prioritas(k, &a.0).cmp(&prioritas(k, &b.0)).then(a.1.total_cmp(&b.1)));
    let (mut nama, mut lihat) = (Vec::<String>::new(), HashSet::new());
    for (mut x, _) in lst {
        let nx = norm(&x);
        // salah ketik sumber data ("Kedongdoro" / "Kedungdoro") -> satu saja
        let sama = nama.iter().any(|s| {
            let ns = norm(s);
            (nx != ns && angka(&x) == angka(s) && rasio(&nx, &ns) >= 0.9)
                || (nx.len().min(ns.len()) >= 12 && (ns.contains(&nx) || nx.contains(&ns)))
        });
        if sama {
            continue;
        }
        if lihat.contains(&nx) {
            // label sama (mis. dua cabang di jalan yang sama) -> beri nomor
            let n = nama.iter().filter(|s| s.starts_with(&x)).count() + 1;
            x = format!("{x} {n}");
        }
        lihat.insert(norm(&x));
        nama.push(x);
    }
    nama.into_iter().take(MAKS_PER_BUTIR).collect()
}

pub fn status_grup(hasil: &Hasil, items: &[Butir]) -> &'static str {
    if items.iter().any(|b| hasil.get(b.0).is_some_and(|v| !v.is_empty())) { "Ada" } else { "Tidak Ada" }
}
