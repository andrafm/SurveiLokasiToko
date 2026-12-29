//! Penulis file Excel (.xlsx) kecil: hanya fitur yang dipakai aplikasi. Port core/xlsx.py.
use flate2::{write::DeflateEncoder, Compression, Crc};
use std::collections::BTreeMap;
use std::io::Write;

const FORMAT_UNIT: &str = r##"#,##0" Unit""##;

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Gaya {
    pub tebal: bool,
    pub warna: Option<&'static str>,
    /// latar kuning
    pub kuning: bool,
    /// garis tipis di keempat sisi
    pub kotak: bool,
    pub tengah: bool,
    /// angka tampil "1.234 Unit"
    pub unit: bool,
}

pub enum Nilai {
    Kosong,
    Teks(String),
    Angka(i64),
}

pub struct Lembar {
    judul: String,
    sel: BTreeMap<(u32, u32), (Nilai, Gaya)>,
    gabung: Vec<String>,
    lebar: BTreeMap<u32, u32>,
}

fn huruf_kolom(mut c: u32) -> String {
    let mut s = String::new();
    while c > 0 {
        s.insert(0, (b'A' + ((c - 1) % 26) as u8) as char);
        c = (c - 1) / 26;
    }
    s
}

fn xml(v: &str) -> String {
    let mut o = String::new();
    for c in v.chars() {
        match c {
            '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' => {}
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

fn nomor<T: PartialEq>(daftar: &mut Vec<T>, k: T) -> usize {
    daftar.iter().position(|x| *x == k).unwrap_or_else(|| {
        daftar.push(k);
        daftar.len() - 1
    })
}

const KEPALA: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const UTAMA: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const PAKET: &str = "http://schemas.openxmlformats.org/package/2006";

impl Lembar {
    pub fn new(judul: &str) -> Self {
        Lembar { judul: judul.into(), sel: BTreeMap::new(), gabung: vec![], lebar: BTreeMap::new() }
    }
    pub fn isi(&mut self, r: u32, c: u32, n: Nilai, g: Gaya) {
        self.sel.insert((r, c), (n, g));
    }
    pub fn gabung(&mut self, r1: u32, c1: u32, r2: u32, c2: u32) {
        self.gabung.push(format!("{}{r1}:{}{r2}", huruf_kolom(c1), huruf_kolom(c2)));
    }
    pub fn lebar(&mut self, c: u32, w: u32) {
        self.lebar.insert(c, w);
    }

    /// (nama berkas di dalam zip, isi)
    pub fn berkas(&self) -> Vec<(&'static str, String)> {
        let mut fonts = vec![(false, None)];
        let mut xfs: Vec<Gaya> = vec![Gaya::default()];
        let (mut ada_kuning, mut ada_kotak, mut ada_unit) = (false, false, false);
        let mut baris: Vec<(u32, String)> = vec![];
        for (&(r, c), (v, g)) in &self.sel {
            nomor(&mut fonts, (g.tebal, g.warna));
            ada_kuning |= g.kuning;
            ada_kotak |= g.kotak;
            ada_unit |= g.unit;
            let s = nomor(&mut xfs, *g);
            let sa = if s > 0 { format!(r#" s="{s}""#) } else { String::new() };
            let rf = format!("{}{r}", huruf_kolom(c));
            let x = match v {
                Nilai::Angka(n) => format!(r#"<c r="{rf}"{sa}><v>{n}</v></c>"#),
                Nilai::Teks(t) if !t.is_empty() => {
                    let t = xml(t);
                    let sp = if t.trim() == t { "" } else { r#" xml:space="preserve""# };
                    format!(r#"<c r="{rf}"{sa} t="inlineStr"><is><t{sp}>{t}</t></is></c>"#)
                }
                _ if s > 0 => format!(r#"<c r="{rf}"{sa}/>"#),
                _ => continue,
            };
            match baris.last_mut() {
                Some(b) if b.0 == r => b.1.push_str(&x),
                _ => baris.push((r, x)),
            }
        }
        let rows: String = baris.iter().map(|(r, x)| format!(r#"<row r="{r}">{x}</row>"#)).collect();
        let kolom = |(n, w): (&u32, &u32)| {
            format!(r#"<col min="{n}" max="{n}" width="{w}" customWidth="1"/>"#)
        };
        let cols: String = self.lebar.iter().map(kolom).collect();
        let cols = if cols.is_empty() { cols } else { format!("<cols>{cols}</cols>") };
        let gab: String = self.gabung.iter().map(|m| format!(r#"<mergeCell ref="{m}"/>"#)).collect();
        let merge = match self.gabung.len() {
            0 => String::new(),
            n => format!(r#"<mergeCells count="{n}">{gab}</mergeCells>"#),
        };
        let sheet = format!(
            r#"{KEPALA}<worksheet xmlns="{UTAMA}" xmlns:r="{REL}">{cols}<sheetData>{rows}</sheetData>{merge}</worksheet>"#
        );

        let font_xml: String = fonts
            .iter()
            .map(|(b, c): &(bool, Option<&str>)| {
                let w = c.map_or(String::new(), |c| format!(r#"<color rgb="FF{c}"/>"#));
                let b = if *b { "<b/>" } else { "" };
                format!(r#"<font>{b}<sz val="11"/>{w}<name val="Calibri"/><family val="2"/></font>"#)
            })
            .collect();
        let mut fill_xml = r#"<fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill>"#.to_string();
        if ada_kuning {
            fill_xml += r#"<fill><patternFill patternType="solid"><fgColor rgb="FFFFFF00"/><bgColor indexed="64"/></patternFill></fill>"#;
        }
        let mut border_xml = "<border><left/><right/><top/><bottom/><diagonal/></border>".to_string();
        if ada_kotak {
            let sisi = |n| format!(r#"<{n} style="thin"><color rgb="FF999999"/></{n}>"#);
            let s: String = ["left", "right", "top", "bottom"].map(sisi).concat();
            border_xml += &format!("<border>{s}<diagonal/></border>");
        }
        let fmt_xml = if ada_unit {
            let f = xml(FORMAT_UNIT);
            format!(r#"<numFmts count="1"><numFmt numFmtId="164" formatCode="{f}"/></numFmts>"#)
        } else {
            String::new()
        };
        let mut xf_xml = r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>"#.to_string();
        for g in &xfs[1..] {
            let f = nomor(&mut fonts, (g.tebal, g.warna));
            let ya = |a: bool, s: &'static str| if a { s } else { "" };
            xf_xml += &format!(
                r#"<xf numFmtId="{}" fontId="{f}" fillId="{}" borderId="{}" xfId="0"{}{}{}{}"#,
                if g.unit { 164 } else { 0 },
                if g.kuning { 2 } else { 0 },
                u8::from(g.kotak),
                ya(g.unit, r#" applyNumberFormat="1""#),
                ya(f > 0, r#" applyFont="1""#),
                ya(g.kuning, r#" applyFill="1""#),
                ya(g.kotak, r#" applyBorder="1""#),
            );
            xf_xml += if g.tengah {
                r#" applyAlignment="1"><alignment horizontal="center"/></xf>"#
            } else {
                "/>"
            };
        }
        let styles = format!(
            r#"{KEPALA}<styleSheet xmlns="{UTAMA}">{fmt_xml}<fonts count="{}">{font_xml}</fonts><fills count="{}">{fill_xml}</fills><borders count="{}">{border_xml}</borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="{}">{xf_xml}</cellXfs><cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#,
            fonts.len(),
            2 + u8::from(ada_kuning),
            1 + u8::from(ada_kotak),
            xfs.len()
        );
        let judul = xml(&self.judul);
        let ct = "application/vnd.openxmlformats-officedocument.spreadsheetml";
        let inti = "application/vnd.openxmlformats-package";
        vec![
            ("[Content_Types].xml", format!(r#"{KEPALA}<Types xmlns="{PAKET}/content-types"><Default Extension="rels" ContentType="{inti}.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{ct}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{ct}.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="{ct}.styles+xml"/><Override PartName="/docProps/core.xml" ContentType="{inti}.core-properties+xml"/></Types>"#)),
            ("_rels/.rels", format!(r#"{KEPALA}<Relationships xmlns="{PAKET}/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="{PAKET}/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#)),
            ("docProps/core.xml", format!(r#"{KEPALA}<cp:coreProperties xmlns:cp="{PAKET}/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{judul}</dc:title><dc:creator>Survei Lokasi Toko</dc:creator></cp:coreProperties>"#)),
            ("xl/workbook.xml", format!(r#"{KEPALA}<workbook xmlns="{UTAMA}" xmlns:r="{REL}"><sheets><sheet name="{judul}" sheetId="1" r:id="rId1"/></sheets></workbook>"#)),
            ("xl/_rels/workbook.xml.rels", format!(r#"{KEPALA}<Relationships xmlns="{PAKET}/relationships"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/styles" Target="styles.xml"/></Relationships>"#)),
            ("xl/worksheets/sheet1.xml", sheet),
            ("xl/styles.xml", styles),
        ]
    }

    pub fn simpan(&self) -> Vec<u8> {
        zip(&self.berkas())
    }
}

/// Arsip zip (deflate) sederhana
fn zip(berkas: &[(&str, String)]) -> Vec<u8> {
    let (mut out, mut pusat) = (Vec::<u8>::new(), Vec::<u8>::new());
    let ukuran = |n: usize| (n as u32).to_le_bytes();
    for (nama, isi) in berkas {
        let mut crc = Crc::new();
        crc.update(isi.as_bytes());
        let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
        // menulis ke Vec di memori tidak bisa gagal
        let padat = e.write_all(isi.as_bytes()).and_then(|()| e.finish()).unwrap_or_default();
        // versi 2.0, nama UTF-8, deflate, waktu 0, tanggal 1-1-1980
        let mut h = vec![20, 0, 0, 8, 8, 0, 0, 0, 0x21, 0];
        h.extend(crc.sum().to_le_bytes());
        h.extend(ukuran(padat.len()));
        h.extend(ukuran(isi.len()));
        h.extend((nama.len() as u16).to_le_bytes());
        h.extend([0, 0]);
        let awal = ukuran(out.len());
        out.extend(b"PK\x03\x04");
        out.extend(&h);
        out.extend(nama.as_bytes());
        out.extend(padat);
        pusat.extend(b"PK\x01\x02\x14\x00");
        pusat.extend(&h);
        pusat.extend([0; 10]);
        pusat.extend(awal);
        pusat.extend(nama.as_bytes());
    }
    let (awal, n) = (ukuran(out.len()), (berkas.len() as u16).to_le_bytes());
    out.extend(&pusat);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend([n, n].concat());
    out.extend(ukuran(pusat.len()));
    out.extend(awal);
    out.extend([0, 0]);
    out
}
