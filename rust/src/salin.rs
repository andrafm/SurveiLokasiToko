//! Teks untuk disalin ke Excel (TAB = pindah sel) dan ekspor .xlsx. Port core/salin.py.
use crate::density::Zona;
use crate::faktor::{status_grup, Hasil, MAKS_PER_BUTIR, STRUKTUR};
use crate::geo::ZONA;
use crate::xlsx::{Gaya, Lembar, Nilai};

pub fn fmt(n: i64) -> String {
    let s = n.unsigned_abs().to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push('.');
        }
        o.push(c);
    }
    if n < 0 { format!("-{o}") } else { o }
}

pub fn nilai(n: i64, satuan: &str, pakai: bool) -> String {
    if pakai { format!("{} {satuan}", fmt(n)) } else { n.to_string() }
}

pub type Baris = Vec<Vec<String>>;

pub fn tsv(rows: &Baris) -> String {
    rows.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n")
}

macro_rules! baris { ($($x:expr),+ $(,)?) => { vec![$($x.to_string()),+] }; }

pub fn baris_ringkas_zona(zona: &[Zona; 4], akses: &[&str; 4], satuan: bool) -> Baris {
    let mut out = vec![];
    for (i, d) in zona.iter().enumerate() {
        out.push(baris![format!("ZONA {}", ZONA[i]), ""]);
        out.push(baris!["DENSITY :", nilai(d.density, "Unit", satuan)]);
        out.push(baris!["AKSES SARANA TRANSPORTASI :", akses[i]]);
        out.push(baris!["MARKET DENSITY :", nilai(d.market, "Unit", satuan)]);
    }
    let total = zona.iter().map(|d| d.market).sum();
    out.push(baris!["TOTAL MARKET DENSITY :", nilai(total, "Unit", satuan)]);
    out
}

pub fn baris_faktor(hasil: &Hasil, kelas: &str, satuan: bool) -> Baris {
    let mut out =
        vec![baris!["VII. FAKTOR/MARKET PENDUKUNG (Radius 500m)"], baris!["VII.I Kelas Jalan", kelas]];
    for (kode, judul, items) in STRUKTUR {
        out.push(baris![format!("{kode} {judul}"), status_grup(hasil, items)]);
        for (k, label, _) in items {
            let nama = hasil.get(k).map_or(&[][..], |v| v);
            let mut b = baris![label, nilai(nama.len() as i64, "Toko", satuan), "Nama Toko :"];
            b.extend(nama.iter().take(MAKS_PER_BUTIR).cloned());
            out.push(b);
        }
    }
    out
}

#[derive(Default, Clone, Debug)]
pub struct Titik {
    pub alamat: String,
    pub koordinat: String,
    pub prov: String,
    pub kab: String,
    pub kec: String,
    pub kel: String,
    pub radius: String,
    pub traffic: String,
    pub speed: String,
    pub jalur: String,
    pub separator: String,
    pub density_kec: i64,
    pub market_share: i64,
    pub type_perumahan: String,
}

pub fn baris_titik(d: &Titik, satuan: bool) -> Baris {
    let ada = |x: bool| if x { "Ada" } else { "Tidak ada" };
    let sep = d.separator.as_str();
    let dengan = |x: &str, s: &str| if satuan { format!("{x} {s}") } else { x.to_string() };
    vec![
        baris!["1. TITIK LOKASI", ""],
        baris!["Alamat", d.alamat],
        baris!["Koordinat", d.koordinat],
        baris!["Provinsi", d.prov],
        baris!["Kota/Kabupaten", d.kab],
        baris!["Kecamatan", d.kec],
        baris!["Kelurahan/Desa", d.kel],
        baris!["Radius Density", d.radius],
        baris!["", ""],
        baris!["V.I Kriteria Jalan", ""],
        baris!["a. Traffic Motor (5 menit)", dengan(&d.traffic, "Motor")],
        baris!["b. Speed Motor", dengan(&d.speed, "KM/Jam")],
        baris!["c. Jalur depan toko", d.jalur],
        baris!["d. Separator Jalan", ada(sep.starts_with("Ada") || sep == "Tidak ada U-Turn")],
        baris!["e. U-Turn", ada(sep == "Ada + U-Turn")],
        baris!["", ""],
        baris!["Kriteria Penduduk", ""],
        baris!["a. Density per Kecamatan", nilai(d.density_kec, "Penduduk", satuan)],
        baris!["b. Market Share", nilai(d.market_share, "Ban Per Bulan", satuan)],
        baris!["c. Type Perumahan", d.type_perumahan],
    ]
}

/// Isi berkas .xlsx
pub fn ekspor_excel(
    titik: &Titik,
    zona: &[Zona; 4],
    akses: &[&str; 4],
    hasil: &Hasil,
    kelas: &str,
    sumber: &[String],
) -> Vec<u8> {
    const BIRU: Option<&str> = Some("1F3FBF");
    let polos = Gaya::default();
    let tebal = Gaya { tebal: true, ..polos };
    let biru = Gaya { tebal: true, warna: BIRU, ..polos };
    let biru_unit = Gaya { unit: true, ..biru };
    let kotak = Gaya { kotak: true, ..polos };
    let t = |s: &str| Nilai::Teks(s.to_string());
    let mut ws = Lembar::new("Survei Lokasi");

    let mut r = 1;
    for b in baris_titik(titik, true) {
        let butir = ["a.", "b.", "c.", "d.", "e."].iter().any(|x| b[0].starts_with(x));
        ws.isi(r, 2, t(&b[0]), if butir || b[0].is_empty() { polos } else { tebal });
        ws.isi(r, 3, t(&b[1]), biru);
        r += 1;
    }
    r += 1;
    ws.isi(r, 2, Nilai::Teks(format!("2. DENSITY/KEPADATAN PENDUDUK (Radius {})", titik.radius)), tebal);
    let top = r + 1;
    for (z, d) in zona.iter().enumerate() {
        let col = 1 + 4 * z as u32;
        let judul = Gaya { kuning: true, tengah: true, ..tebal };
        ws.isi(top, col, Nilai::Teks(format!("ZONA {}", ZONA[z])), judul);
        ws.gabung(top, col, top, col + 2);
        for (c, h) in (col..).zip(["No.", "Nama Jalan/Gang", "Jumlah Hunian"]) {
            ws.isi(top + 1, c, t(h), tebal);
        }
        for i in 0..25 {
            let rr = top + 2 + i;
            ws.isi(rr, col, Nilai::Teks(format!("{}.", i + 1)), kotak);
            match d.rows.get(i as usize) {
                Some((nama, unit)) => {
                    ws.isi(rr, col + 1, t(nama), kotak);
                    ws.isi(rr, col + 2, Nilai::Angka(*unit), Gaya { warna: BIRU, unit: true, ..kotak });
                }
                None => {
                    ws.isi(rr, col + 1, Nilai::Kosong, kotak);
                    ws.isi(rr, col + 2, Nilai::Kosong, kotak);
                }
            }
        }
        for (rr, label, v, g) in [
            (top + 27, "DENSITY :", Nilai::Angka(d.density), biru_unit),
            (top + 28, "AKSES SARANA TRANSPORTASI :", t(akses[z]), biru),
            (top + 29, "MARKET DENSITY :", Nilai::Angka(d.market), biru_unit),
        ] {
            ws.isi(rr, col, t(label), tebal);
            ws.isi(rr, col + 2, v, g);
        }
        for (c, w) in (col..).zip([5, 30, 15]) {
            ws.lebar(c, w);
        }
    }
    r = top + 31;
    ws.isi(r, 2, t("TOTAL MARKET DENSITY :"), tebal);
    ws.isi(r, 3, Nilai::Angka(zona.iter().map(|d| d.market).sum()), biru_unit);
    r += 2;
    for b in baris_faktor(hasil, kelas, true) {
        for (i, v) in b.iter().enumerate() {
            let g = match i {
                0 if v.starts_with("VII") => tebal,
                1 => biru,
                _ => polos,
            };
            ws.isi(r, 2 + i as u32, t(v), g);
        }
        r += 1;
    }
    r += 1;
    ws.isi(r, 2, t("Sumber data:"), tebal);
    for s in sumber {
        r += 1;
        ws.isi(r, 2, t(s), polos);
    }
    ws.simpan()
}
