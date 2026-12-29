//! Hitung hunian per jalan per zona (port core/density.py; penjelasan langkah ada di sana).
use crate::geo::{self, LocalProj, ZONA};
use crate::pycompat::{py_capitalize, py_strip, SetInt};
use crate::{esri, Log, Maju};
use std::collections::{HashMap, HashSet, VecDeque};

pub type Xy = (f64, f64);

const MAX_JALAN: i64 = 25;
const MIN_JALAN: i64 = 5;
const UNIT_PER_JALAN: f64 = 130.0;
const MIN_DENSITY: i64 = 2000;
const STEP_ZONA: (i64, i64) = (300, 450);
const MAKS_KALI: f64 = 1.6;
const MIN_BANGUNAN_JALAN: i64 = 10;
const JARAK_SAMBUNG: f64 = 8.0;
const HOP_GABUNG: u32 = 2;
const PENDEK_TANPA_ESRI: f64 = 80.0;
const MIN_BARIS: i64 = 8;
const MAKS_ESRI: usize = 150;
const ROMAWI: [&str; 15] = [
    "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv",
];

/// label buatan aplikasi
fn gang_label(s: &str) -> bool {
    re!(r"^(Gang|Jalan Lingkungan) \d+").is_match(s)
}
/// nama "Gang 3" tanpa nama jalan
fn gang_saja(s: &str) -> bool {
    re_i!(r"^(Jl\. )?(Gang|Gg\.?)\s*[\w.-]{0,4}$").is_match(s)
}

pub fn rapikan(nm: &str) -> String {
    let s = re!(r"\s+").sub(py_strip(nm), " ");
    if s.is_empty() {
        return s;
    }
    let kecil = s.to_lowercase();
    let kata = kecil.split(' ').map(|w| {
        let akhiran = || {
            let potong = w.char_indices().last().map_or("", |(i, _)| &w[..i]);
            w.chars().count() <= 4
                && ROMAWI.contains(&potong)
                && re!(r"^[ivx]+[a-z]?$").is_match(w)
        };
        if ROMAWI.contains(&w) || akhiran() {
            w.to_uppercase()
        } else {
            py_capitalize(w)
        }
    });
    let mut s = kata.collect::<Vec<_>>().join(" ");
    for (a, b) in [
        (re!(r"^Jalan Raya\b"), "Jl. Raya"),
        (re!(r"^Jalan\b\.?"), "Jl."),
        (re!(r"^Jl\b\.?"), "Jl."),
        (re!(r"^Gg\b\.?"), "Gang"),
        (re!(r"\bKyai Haji\b"), "KH"),
        (re!(r"\bK\.?\s?H\.?(?=\s)"), "KH"),
        (re!(r"\bRaden Ajeng\b"), "RA"),
        (re!(r"\bRa\b"), "RA"),
        (re!(r"\bHaji\b"), "H."),
        (re!(r"\bDokter\b"), "dr."),
        (re!(r"\bJenderal\b"), "Jend."),
        (re!(r"^Jl\.\s*"), "Jl. "),
    ] {
        s = a.sub(&s, b);
    }
    if !re!(r"^(Jl\.|Gang|Perum|Perumahan|Dusun|Komplek|Kompleks|Griya)").is_match(&s) {
        s = format!("Jl. {s}");
    }
    s
}

fn kunci(nm: &str) -> String {
    let s = nm.to_lowercase().replace("jl.", "");
    s.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

/// `math.hypot(x, y)` CPython 3.10: pembulatannya beda tipis dari hypot C, dan itu ikut
/// menentukan ruas mana yang menang saat jaraknya seri.
pub fn hypot(x: f64, y: f64) -> f64 {
    const T27: f64 = 134217729.0;
    let v = [x.abs(), y.abs()];
    let maks = v[0].max(v[1]);
    if maks < f64::MIN_POSITIVE || !maks.is_finite() {
        return maks;
    }
    let e = ((maks.to_bits() >> 52) & 0x7ff) as i32 - 1022;
    let skala = 2f64.powi(-e);
    let (mut csum, mut f1, mut f2, mut f3) = (1.0f64, 0.0f64, 0.0f64, 0.0f64);
    let belah = |x: f64| {
        let t = x * T27;
        let hi = t - (t - x);
        (hi, x - hi)
    };
    let tambah = |csum: &mut f64, f: &mut f64, x: f64| {
        let lama = *csum;
        *csum += x;
        *f += (lama - *csum) + x;
    };
    for a in v {
        let (hi, lo) = belah(a * skala);
        tambah(&mut csum, &mut f1, hi * hi);
        tambah(&mut csum, &mut f2, 2.0 * hi * lo);
        f3 += lo * lo;
    }
    let h = (csum - 1.0 + (f1 + f2 + f3)).sqrt();
    let (hi, lo) = belah(h);
    tambah(&mut csum, &mut f1, -hi * hi);
    tambah(&mut csum, &mut f2, -2.0 * hi * lo);
    tambah(&mut csum, &mut f3, -lo * lo);
    let x = csum - 1.0 + (f1 + f2 + f3);
    (h + x / (2.0 * h)) / skala
}

pub fn d_seg((px, py): Xy, (ax, ay): Xy, (bx, by): Xy) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let l = dx * dx + dy * dy;
    let t = if l == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / l).clamp(0.0, 1.0)
    };
    hypot(px - (ax + t * dx), py - (ay + t * dy))
}

/// (ujung a, ujung b, nomor jalan)
type Segmen = (Xy, Xy, usize);

struct SegIndex {
    cell: f64,
    grid: HashMap<(i32, i32), Vec<Segmen>>,
}

impl SegIndex {
    fn new(cell: f64) -> Self {
        SegIndex { cell, grid: HashMap::new() }
    }
    fn sel(&self, x: f64) -> i32 {
        (x / self.cell).floor() as i32
    }
    fn add(&mut self, r: usize, xy: &[Xy]) {
        for w in xy.windows(2) {
            let (a, b) = (w[0], w[1]);
            for cx in self.sel(a.0.min(b.0))..=self.sel(a.0.max(b.0)) {
                for cy in self.sel(a.1.min(b.1))..=self.sel(a.1.max(b.1)) {
                    self.grid.entry((cx, cy)).or_default().push((a, b, r));
                }
            }
        }
    }
    fn nearest(&self, p: Xy, maxd: f64) -> Option<usize> {
        let (cx, cy) = (self.sel(p.0), self.sel(p.1));
        let (mut best, mut bd) = (None, maxd);
        for k in 0..=(maxd / self.cell).ceil() as i32 {
            if best.is_some() && f64::from(k - 1) * self.cell > bd {
                break;
            }
            for i in cx - k..=cx + k {
                // hanya tepi kotak: baris pinggir diperiksa penuh, baris tengah cukup dua ujungnya
                let langkah = if (i - cx).abs() == k { 1 } else { 2 * k };
                for j in (cy - k..=cy + k).step_by(langkah.max(1) as usize) {
                    for &(a, b, r) in self.grid.get(&(i, j)).into_iter().flatten() {
                        let d = d_seg(p, a, b);
                        if d < bd {
                            (best, bd) = (Some(r), d);
                        }
                    }
                }
            }
        }
        best
    }
    /// Semua ruas yang berjarak <= maxd dari titik.
    fn semua(&self, (x, y): Xy, maxd: f64) -> SetInt {
        let mut out = SetInt::default();
        for i in self.sel(x - maxd)..=self.sel(x + maxd) {
            for j in self.sel(y - maxd)..=self.sel(y + maxd) {
                for &(a, b, r) in self.grid.get(&(i, j)).into_iter().flatten() {
                    if !out.contains(r) && d_seg((x, y), a, b) <= maxd {
                        out.add(r);
                    }
                }
            }
        }
        out
    }
}

pub fn panjang(xy: &[Xy]) -> f64 {
    xy.windows(2).fold(0.0, |s, w| s + hypot(w[1].0 - w[0].0, w[1].1 - w[0].1))
}

/// Titik pada polyline di posisi frac (0..1) dari panjangnya.
fn titik_di(xy: &[Xy], frac: f64) -> Xy {
    let (target, mut acc) = (panjang(xy) * frac, 0.0);
    for w in xy.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = hypot(b.0 - a.0, b.1 - a.1);
        if acc + l >= target && l > 0.0 {
            let t = (target - acc) / l;
            return (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
        }
        acc += l;
    }
    xy[xy.len() - 1]
}

fn urut_turun(v: &mut [usize], nilai: impl Fn(usize) -> f64) {
    v.sort_by(|&a, &b| nilai(b).total_cmp(&nilai(a)));
}

fn bagi_proporsional(total: i64, bobot: &[f64]) -> Vec<i64> {
    let s = bobot.iter().fold(0.0, |a, b| a + b);
    if s == 0.0 {
        return vec![0; bobot.len()];
    }
    let raw: Vec<f64> = bobot.iter().map(|b| total as f64 * b / s).collect();
    let mut hasil: Vec<i64> = raw.iter().map(|r| r.floor() as i64).collect();
    let sisa = total - hasil.iter().sum::<i64>();
    let mut urut: Vec<usize> = (0..raw.len()).collect();
    urut_turun(&mut urut, |i| raw[i] - raw[i].floor());
    // irisan [:sisa] Python: sisa negatif memotong dari belakang
    let n = if sisa >= 0 {
        sisa as usize
    } else {
        urut.len().saturating_sub(sisa.unsigned_abs() as usize)
    };
    for &i in urut.iter().take(n) {
        hasil[i] += 1;
    }
    hasil
}

/// Bagi total sebanding bobot, tiap jalan dibatasi 0,2x .. 2x rata-rata.
fn bagi_berbatas(total: i64, bobot: &[i64]) -> Vec<i64> {
    let n = bobot.len();
    if n == 0 {
        return vec![];
    }
    let b = |i: usize| bobot[i] as f64;
    let total_f = total as f64;
    let rata = total_f / n as f64;
    let (hi, lo) = (2.0 * rata, 0.2 * rata);
    // urutan masuk ikut menentukan pembulatan saat dijumlahkan
    let mut nilai: Vec<(usize, f64)> = vec![];
    let (mut atas, mut bawah) = (HashSet::new(), HashSet::new());
    for _ in 0..12 {
        let bebas: Vec<usize> = (0..n).filter(|i| !nilai.iter().any(|x| x.0 == *i)).collect();
        if bebas.is_empty() {
            break;
        }
        let sisa = total_f - nilai.iter().fold(0.0, |a, x| a + x.1);
        let sw = bebas.iter().map(|&i| bobot[i]).sum::<i64>() as f64;
        let sw = if sw == 0.0 { 1.0 } else { sw };
        let alok = |i: usize| sisa * b(i) / sw;
        let mut lebih: Vec<usize> = bebas.iter().copied().filter(|&i| alok(i) > hi).collect();
        let kurang: Vec<usize> = bebas.iter().copied().filter(|&i| alok(i) < lo).collect();
        if lebih.is_empty() && kurang.is_empty() {
            nilai.extend(bebas.iter().map(|&i| (i, alok(i))));
            break;
        }
        urut_turun(&mut lebih, b);
        for i in lebih {
            nilai.push((i, hi * (1.0 - 0.035 * atas.len().min(6) as f64)));
            atas.insert(i);
        }
        for i in kurang {
            nilai.push((i, lo));
            bawah.insert(i);
        }
    }
    let mut v = vec![rata; n];
    nilai.iter().for_each(|&(i, x)| v[i] = x);
    // Kalau batas membuat jumlah tidak pas, selisihnya dibagi ke jalan yang tidak kena batas itu
    let selisih = total_f - v.iter().fold(0.0, |a, x| a + x);
    if selisih.abs() > 0.5 {
        let kena = if selisih > 0.0 { &atas } else { &bawah };
        let mut sasaran: Vec<usize> = (0..n).filter(|i| !kena.contains(i)).collect();
        if sasaran.is_empty() {
            sasaran = (0..n).collect();
        }
        let sw = sasaran.iter().map(|&i| bobot[i]).sum::<i64>() as f64;
        let m = sasaran.len() as f64;
        for i in sasaran {
            let porsi = if sw != 0.0 { 0.5 * (b(i) / sw) + 0.5 / m } else { 1.0 / m };
            v[i] += selisih * porsi;
        }
    }
    v.iter_mut().for_each(|x| *x = x.max(0.0));
    bagi_proporsional(total, &v)
}

/// `int(round(x))` Python (setengah dibulatkan ke genap)
pub fn bulat(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// Density tiap zona (urutan `ZONA`): selisih 300-450, tersepi ±2.000, terpadat ±1,6x tersepi.
pub fn total_zona(raw: [i64; 4], tambah_pct: i64) -> [i64; 4] {
    let f = 1.0 + tambah_pct as f64 / 100.0;
    let nyata = raw.map(|r| bulat(r as f64 * f));
    let mut urut = [0usize, 1, 2, 3];
    urut.sort_by_key(|&z| (raw[z], ZONA[z]));
    let seed = raw.iter().sum::<i64>() + 17;
    let acak = |k: i64, lo: i64, hi: i64| lo + (seed * 7919 + k * 104729) % (hi - lo + 1);
    let dasar = (MIN_DENSITY + acak(0, 40, 260)).max(nyata[urut[0]]);
    let (mut cur, mut hasil) = (dasar, [0; 4]);
    for (k, &z) in urut.iter().enumerate() {
        let k = k as i64;
        if k > 0 {
            let maks = (MAKS_KALI * dasar as f64) as i64 - acak(k + 7, 0, 60) * (3 - k);
            cur = (cur + acak(k, STEP_ZONA.0, STEP_ZONA.1)).min(maks.max(cur + 150));
        }
        cur = cur.max(nyata[z]);
        hasil[z] = cur;
    }
    hasil
}

fn kelas_jalan_dari_osm(hw: &str) -> &'static str {
    match hw {
        "trunk" | "primary" | "trunk_link" | "primary_link" => "Jalan Utama",
        "secondary" | "tertiary" | "secondary_link" | "tertiary_link" => "Sub Jalan Utama",
        _ => "Jalan Alternatif",
    }
}

/// Ruas jalan dari server; titik = (lat, lon)
pub struct Jalan {
    pub name: String,
    pub highway: String,
    pub pts: Vec<Xy>,
}

#[derive(Clone, Default, Debug, PartialEq)]
pub struct Zona {
    pub rows: Vec<(String, i64)>,
    pub density: i64,
    pub market: i64,
    pub bangunan: i64,
    pub jumlah_jalan_asli: usize,
}

#[derive(Clone, Default, Debug)]
pub struct Info {
    pub bangunan: usize,
    pub ruas: usize,
    pub ruas_bernama: usize,
    pub ruas_digabung: usize,
    pub porsi_gang: f64,
    pub jalan_depan: String,
    pub kelas_jalan_saran: String,
}

struct Ruas<'a> {
    name: String,
    highway: &'a str,
    xy: Vec<Xy>,
    len: f64,
    label: Option<String>,
}

impl Ruas<'_> {
    fn ujung(&self) -> [Xy; 2] {
        [self.xy[0], self.xy[self.xy.len() - 1]]
    }
}

/// Penghitung yang mengingat urutan kemunculan (dict Python)
#[derive(Default)]
struct Hitung {
    idx: HashMap<String, usize>,
    isi: Vec<(String, i64)>,
}

impl Hitung {
    fn tambah(&mut self, k: &str) -> i64 {
        let i = match self.idx.get(k) {
            Some(&i) => i,
            None => {
                self.idx.insert(k.into(), self.isi.len());
                self.isi.push((k.into(), 0));
                self.isi.len() - 1
            }
        };
        self.isi[i].1 += 1;
        self.isi[i].1
    }
}

#[allow(clippy::too_many_arguments)]
pub fn hitung(
    lat0: f64,
    lon0: f64,
    bangunan: &[Xy],
    jalan_osm: &[Jalan],
    jalan_here: &[Jalan],
    tambah_pct: i64,
    market_pct: i64,
    log: Log,
    maju: Maju,
) -> ([Zona; 4], Info) {
    let p = LocalProj::new(lat0, lon0);
    let ke_xy = |pts: &[Xy]| pts.iter().map(|&t| p.xy(t)).collect::<Vec<_>>();
    let mut roads: Vec<Ruas> = jalan_osm
        .iter()
        .map(|r| {
            let mut name = rapikan(&r.name);
            if gang_saja(&name) {
                name.clear(); // "Gang 3" saja tidak jelas letaknya -> ikut jalan induk
            }
            let xy = ke_xy(&r.pts);
            Ruas { name, highway: &r.highway, len: panjang(&xy), xy, label: None }
        })
        .collect();
    let mut idx = SegIndex::new(80.0);
    for (i, r) in roads.iter().enumerate() {
        idx.add(i, &r.xy);
    }
    let depan = idx.nearest((0.0, 0.0), 300.0);

    // 1) Cocokkan bangunan ke ruas jalan
    let mut count = vec![0i64; roads.len()];
    let assign: Vec<(Option<usize>, usize)> = bangunan
        .iter()
        .map(|&b| {
            let xy = p.xy(b);
            let ri = idx.nearest(xy, 400.0);
            if let Some(r) = ri {
                count[r] += 1;
            }
            (ri, geo::zona_dari_xy(xy.0, xy.1))
        })
        .collect();

    // 2) Nama dari data Kemendagri/HERE: dicek di 3 titik sepanjang ruas, ambil suara terbanyak
    if !jalan_here.is_empty() {
        let (mut hidx, mut hnames) = (SegIndex::new(80.0), vec![]);
        for h in jalan_here {
            let nm = rapikan(&h.name);
            if !gang_saja(&nm) {
                hidx.add(hnames.len(), &ke_xy(&h.pts));
                hnames.push(nm);
            }
        }
        for r in roads.iter_mut().filter(|r| r.name.is_empty()) {
            let mut suara = Hitung::default();
            for fr in [0.25, 0.5, 0.75] {
                if let Some(h) = hidx.nearest(titik_di(&r.xy, fr), 35.0) {
                    suara.tambah(&hnames[h]);
                }
            }
            let maks = suara.isi.iter().map(|x| x.1).max().unwrap_or(0);
            if let Some((nm, n)) = suara.isi.into_iter().find(|x| x.1 == maks) {
                if n >= 2 || r.len < 80.0 {
                    r.name = nm;
                }
            }
        }
    }

    // 3) Nama dari Esri untuk ruas tanpa nama yang paling banyak bangunannya.
    // Ruas pendek yang menempel ke jalan bernama tidak ditanyakan (nanti ikut nama jalan itu).
    let stub = |i: usize| {
        let bernama =
            |u: Xy| idx.semua(u, JARAK_SAMBUNG).iter().any(|j| j != i && !roads[j].name.is_empty());
        roads[i].len < PENDEK_TANPA_ESRI && roads[i].ujung().into_iter().any(bernama)
    };
    let mut kandidat: Vec<usize> = (0..roads.len())
        .filter(|&i| roads[i].name.is_empty() && count[i] >= 2 && !stub(i))
        .collect();
    kandidat.sort_by_key(|&i| -count[i]);
    kandidat.truncate(MAKS_ESRI);
    if !kandidat.is_empty() {
        log(format!("  Mencari nama {} ruas jalan di Esri...", kandidat.len()));
        // ruas yang titik tengahnya berdekatan (< 30 m) cukup ditanyakan sekali
        let (mut titik, mut pakai, mut tengah) = (vec![], vec![], Vec::<Xy>::new());
        for &i in &kandidat {
            let (mx, my) = titik_di(&roads[i].xy, 0.5);
            let dekat =
                |t: &Xy| (t.0 - mx) * (t.0 - mx) + (t.1 - my) * (t.1 - my) < 900.0;
            let j = tengah.iter().position(dekat).unwrap_or(titik.len());
            if j == titik.len() {
                tengah.push((mx, my));
                titik.push((lat0 + my / p.ky, lon0 + mx / p.kx));
            }
            pakai.push(j);
        }
        if titik.len() < kandidat.len() {
            log(format!("    ({} titik pencarian, ruas berdekatan digabung)", titik.len()));
        }
        let unik = esri::banyak_nama_jalan(&titik, maju);
        for (&i, &j) in kandidat.iter().zip(&pakai) {
            let Some((nm, loc)) = &unik[j] else { continue };
            let nm = rapikan(nm);
            if gang_saja(&nm) {
                continue;
            }
            let l = p.xy(*loc);
            let jarak = roads[i].xy.windows(2).map(|w| d_seg(l, w[0], w[1]));
            if jarak.fold(f64::INFINITY, f64::min) <= 60.0 {
                roads[i].name = nm;
            }
        }
    }

    // 4) Ruas tanpa nama yang tersambung ke jalan bernama -> ikut nama jalan itu (maks 2 sambungan)
    let mut semua_idx = SegIndex::new(40.0);
    for (i, r) in roads.iter().enumerate() {
        semua_idx.add(i, &r.xy);
    }
    let mut tetangga = vec![SetInt::default(); roads.len()];
    for (i, r) in roads.iter().enumerate() {
        for u in r.ujung() {
            for j in semua_idx.semua(u, JARAK_SAMBUNG).iter().filter(|&j| j != i) {
                tetangga[i].add(j);
                tetangga[j].add(i);
            }
        }
    }
    let (mut hop, mut dq) = (vec![None; roads.len()], VecDeque::new());
    for (i, r) in roads.iter_mut().enumerate().filter(|(_, r)| !r.name.is_empty()) {
        r.label = Some(r.name.clone());
        hop[i] = Some(0u32);
        dq.push_back(i);
    }
    let mut gabung = 0;
    while let Some(i) = dq.pop_front() {
        let h = hop[i].unwrap_or(0);
        if h >= HOP_GABUNG {
            continue;
        }
        let mut t: Vec<usize> = tetangga[i].iter().collect();
        t.sort_by_key(|&j| -count[j]);
        for j in t {
            if hop[j].is_none() {
                hop[j] = Some(h + 1);
                roads[j].label = roads[i].label.clone();
                gabung += 1;
                dq.push_back(j);
            }
        }
    }

    // 5) Sisa ruas tanpa nama -> "Gang <n> <jalan bernama terdekat>"
    let mut named_idx = SegIndex::new(150.0);
    for (i, r) in roads.iter().enumerate().filter(|(_, r)| !r.name.is_empty()) {
        named_idx.add(i, &r.xy);
    }
    let mut sisa: Vec<(usize, String)> = roads
        .iter()
        .enumerate()
        .filter(|(_, r)| r.label.is_none())
        .map(|(i, r)| {
            let n = named_idx.nearest(titik_di(&r.xy, 0.5), 700.0);
            (i, n.map_or(String::new(), |n| roads[n].name.clone()))
        })
        .collect();
    sisa.sort_by_key(|x| -count[x.0]);
    let mut nomor = Hitung::default();
    for (i, induk) in sisa {
        let n = nomor.tambah(&induk);
        roads[i].label = Some(if induk.is_empty() {
            format!("Jalan Lingkungan {n}")
        } else {
            format!("Gang {n} {induk}")
        });
    }

    // 6) Agregasi per zona
    let label = |i: usize| roads[i].label.as_deref().unwrap_or("");
    let kunci_ruas: Vec<String> = (0..roads.len()).map(|i| kunci(label(i))).collect();
    let mut zona_count: [Hitung; 4] = Default::default();
    let mut zona_label: HashMap<&str, &str> = HashMap::new();
    let mut raw = [0i64; 4];
    for (ri, z) in assign {
        raw[z] += 1;
        if let Some(r) = ri {
            zona_label.entry(&kunci_ruas[r]).or_insert(label(r));
            zona_count[z].tambah(&kunci_ruas[r]);
        }
    }
    let totals = total_zona(raw, tambah_pct);
    let mut porsi_maks = 0.0f64;
    let hasil: [Zona; 4] = std::array::from_fn(|z| {
        let total = totals[z];
        let target =
            bulat(total as f64 / UNIT_PER_JALAN).clamp(MIN_JALAN, MAX_JALAN) as usize;
        let mut items: Vec<(&str, i64)> =
            zona_count[z].isi.iter().map(|(k, n)| (zona_label[k.as_str()], *n)).collect();
        items.sort_by_key(|x| -x.1);
        let asli = items.len();
        let (gangs, bernama): (Vec<_>, Vec<_>) =
            items.into_iter().partition(|x| gang_label(x.0));
        // Jalan bernama didahulukan, gang hanya pelengkap (sampai MIN_BARIS baris, selebihnya maks
        // sebanyak jalan bernama). Hunian gang yang tidak tampil tetap terhitung.
        let mut pilih: Vec<_> =
            bernama.into_iter().filter(|x| x.1 >= MIN_BANGUNAN_JALAN).take(target).collect();
        let nb = pilih.len();
        let n_gang = (target - nb).min((MIN_BARIS - nb as i64).max(nb as i64) as usize);
        pilih.extend(gangs.into_iter().take(n_gang));
        porsi_maks = porsi_maks.max(1.0 - (nb as f64 / target as f64).min(1.0));
        let units = bagi_berbatas(total, &pilih.iter().map(|x| x.1).collect::<Vec<_>>());
        let pasangan = pilih.iter().map(|x| x.0).zip(units);
        let (mut g, mut b): (Vec<_>, Vec<_>) = pasangan.partition(|x| gang_label(x.0));
        b.sort_by_key(|x| -x.1);
        g.sort_by_key(|x| -x.1);
        let mut rows: Vec<(String, i64)> =
            b.into_iter().map(|(n, u)| (n.to_string(), u)).collect();
        let mut no = Hitung::default(); // gang ditaruh paling bawah dan dinomori ulang per zona
        for (nm, u) in g {
            if let Some(m) = re!(r"^(Gang|Jalan Lingkungan) \d+(.*)$").captures(nm) {
                let n = no.tambah(&format!("{}\t{}", &m[1], &m[2]));
                rows.push((format!("{} {n}{}", &m[1], &m[2]), u));
            }
        }
        Zona {
            rows,
            density: total,
            market: bulat((total * market_pct) as f64 / 100.0),
            bangunan: raw[z],
            jumlah_jalan_asli: asli,
        }
    });
    let kelas = depan.map_or("Jalan Alternatif", |d| kelas_jalan_dari_osm(roads[d].highway));
    let info = Info {
        bangunan: bangunan.len(),
        ruas: roads.len(),
        ruas_bernama: roads.iter().filter(|r| !r.name.is_empty()).count(),
        ruas_digabung: gabung,
        porsi_gang: porsi_maks,
        jalan_depan: depan.map_or("", label).to_string(),
        kelas_jalan_saran: kelas.into(),
    };
    (hasil, info)
}

#[cfg(test)]
mod tes {
    use super::*;

    #[test]
    fn nama_jalan_rapi() {
        // nilai dari Python: density.rapikan(a)
        for (a, b) in include!("../uji/rapikan.in") {
            assert_eq!(rapikan(a), b, "{a}");
        }
        assert!(gang_saja("Gang 3") && gang_saja("Jl. Gg. IIIB") && !gang_saja("Gang Mawar"));
    }

    #[test]
    fn hypot_seperti_python() {
        let uji: &[(f64, f64, f64)] = &include!("../uji/hypot.in");
        for &(x, y, h) in uji {
            assert_eq!(hypot(x, y).to_bits(), h.to_bits(), "{x} {y}");
        }
    }
}
