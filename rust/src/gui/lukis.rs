//! Melukis hasil egui ke memori gambar dengan CPU. Tanpa OpenGL: hemat ±65 MB RAM driver kartu
//! grafis, dan jalan juga di PC tanpa OpenGL / Remote Desktop.
use egui::epaint::{Mesh, Primitive, Vertex};
use egui::{ClippedPrimitive, Color32, Rect, TextureId, TexturesDelta};
use std::collections::HashMap;

struct Tekstur {
    lebar: usize,
    tinggi: usize,
    isi: Vec<Color32>,
}

#[derive(Default)]
pub struct Pelukis {
    tekstur: HashMap<TextureId, Tekstur>,
}

/// Bidang gambar `lebar` x `tinggi`, tiap piksel 0x00RRGGBB
pub struct Kanvas<'a> {
    pub isi: &'a mut [u32],
    pub lebar: usize,
    pub tinggi: usize,
}

/// x / 255, dibulatkan (tepat untuk 0..=65025)
fn per255(x: u32) -> u32 {
    (x + 128 + ((x + 128) >> 8)) >> 8
}

/// Timpa piksel dengan warna premultiplied
fn timpa(d: &mut u32, s: [u8; 4]) {
    let baru = |g: u32, s: u8| u32::from(s) << g;
    if s[3] == 255 {
        *d = baru(16, s[0]) | baru(8, s[1]) | u32::from(s[2]);
        return;
    }
    let sisa = 255 - u32::from(s[3]);
    let k = |g: u32, s: u8| (per255(((*d >> g) & 255) * sisa) + u32::from(s)).min(255) << g;
    *d = k(16, s[0]) | k(8, s[1]) | k(0, s[2]);
}

fn kali(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|i| per255(u32::from(a[i]) * u32::from(b[i])) as u8)
}

/// Nilai yang berubah rata di seluruh segitiga: `awal + x * dx + y * dy`
#[derive(Clone, Copy)]
struct Bidang {
    awal: f32,
    dx: f32,
    dy: f32,
}

impl Tekstur {
    fn titik(&self, x: isize, y: isize) -> [u8; 4] {
        let x = x.clamp(0, self.lebar as isize - 1) as usize;
        let y = y.clamp(0, self.tinggi as isize - 1) as usize;
        self.isi[y * self.lebar + x].to_array()
    }
    /// Campuran 4 titik terdekat; `u`, `v` dalam satuan titik tekstur
    fn halus(&self, u: f32, v: f32) -> [u8; 4] {
        let (u, v) = (u - 0.5, v - 0.5);
        let (x, y) = (u.floor(), v.floor());
        let (fx, fy) = (u - x, v - y);
        let (x, y) = (x as isize, y as isize);
        let t = [self.titik(x, y), self.titik(x + 1, y), self.titik(x, y + 1), self.titik(x + 1, y + 1)];
        let b = [(1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy];
        std::array::from_fn(|i| ((0..4).map(|n| f32::from(t[n][i]) * b[n]).sum::<f32>() + 0.5) as u8)
    }
}

impl Pelukis {
    pub fn pasang(&mut self, d: &TexturesDelta) {
        for (id, g) in d.set.iter().flat_map(|(id, v)| v.iter().map(move |g| (id, g))) {
            let egui::ImageData::Color(baru) = &g.image;
            let [w, h] = baru.resolution();
            match (g.pos, self.tekstur.get_mut(id)) {
                (Some([x, y]), Some(t)) => {
                    for (n, b) in baru.pixels().chunks(w).enumerate() {
                        let i = (y + n) * t.lebar + x;
                        t.isi[i..i + w].copy_from_slice(b);
                    }
                }
                _ => {
                    self.tekstur.insert(*id, Tekstur { lebar: w, tinggi: h, isi: baru.pixels().to_vec() });
                }
            }
        }
    }

    pub fn lepas(&mut self, d: &TexturesDelta) {
        for id in &d.free {
            self.tekstur.remove(id);
        }
    }

    /// `ppp` = piksel per titik (1.25 untuk skala layar 125%)
    pub fn lukis(&self, k: &mut Kanvas, ppp: f32, isi: &[ClippedPrimitive]) {
        for p in isi {
            let Primitive::Mesh(m) = &p.primitive else { continue };
            let Some(t) = self.tekstur.get(&m.texture_id) else { continue };
            jaring(k, t, ppp, p.clip_rect, m);
        }
    }
}

fn jaring(k: &mut Kanvas, t: &Tekstur, ppp: f32, klip: Rect, m: &Mesh) {
    let px = |v: f32, maks: usize| ((v * ppp).round().max(0.0) as usize).min(maks);
    let klip = [
        px(klip.left(), k.lebar),
        px(klip.top(), k.tinggi),
        px(klip.right(), k.lebar),
        px(klip.bottom(), k.tinggi),
    ];
    if klip[0] >= klip[2] || klip[1] >= klip[3] {
        return;
    }
    // tulisan dilukis 1:1 dengan titik teksturnya, gambar (peta, ikon) bisa diperkecil
    let halus = !matches!(m.texture_id, TextureId::Managed(0));
    for s in m.indices.as_chunks::<3>().0 {
        let v = [0, 1, 2].map(|n| m.vertices[s[n] as usize]);
        segitiga(k, t, ppp, klip, v, halus);
    }
}

fn segitiga(k: &mut Kanvas, t: &Tekstur, ppp: f32, klip: [usize; 4], v: [Vertex; 3], halus: bool) {
    let mut p = v.map(|v| (v.pos.y * ppp, v.pos.x * ppp)); // (y, x)
    let (y0, x0) = p[0];
    let (y1, x1, y2, x2) = (p[1].0 - y0, p[1].1 - x0, p[2].0 - y0, p[2].1 - x0);
    let luas = x1 * y2 - x2 * y1;
    if luas == 0.0 || !luas.is_finite() {
        return;
    }
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // piksel dilukis kalau titik tengahnya di dalam; tepi bersama dua segitiga hanya kena sekali
    let batas = |v: f32, a: usize, b: usize| ((v - 0.5).ceil().max(a as f32) as usize).min(b);
    let (atas, bawah) = (batas(p[0].0, klip[1], klip[3]), batas(p[2].0, klip[1], klip[3]));
    if atas >= bawah {
        return;
    }
    let sisi = |a: (f32, f32), b: (f32, f32), y: f32| a.1 + (b.1 - a.1) * ((y - a.0) / (b.0 - a.0));

    let bidang = |f: &dyn Fn(&Vertex) -> f32| {
        let (a, b, c) = (f(&v[0]), f(&v[1]), f(&v[2]));
        let dx = ((b - a) * y2 - (c - a) * y1) / luas;
        let dy = ((c - a) * x1 - (b - a) * x2) / luas;
        Bidang { awal: a - x0 * dx - y0 * dy, dx, dy }
    };
    let satu_warna = v[0].color == v[1].color && v[1].color == v[2].color;
    let polos = v[0].uv == v[1].uv && v[1].uv == v[2].uv; // hanya warna, tanpa tulisan / gambar
    let u = bidang(&|v| v.uv.x * t.lebar as f32);
    let w = bidang(&|v| v.uv.y * t.tinggi as f32);
    let warna = [0, 1, 2, 3].map(|i| bidang(&|v| f32::from(v.color.to_array()[i])));
    let ambil = |x: f32, y: f32| {
        let (u, w) = (u.awal + u.dx * x + u.dy * y, w.awal + w.dx * x + w.dy * y);
        if halus { t.halus(u, w) } else { t.titik(u.floor() as isize, w.floor() as isize) }
    };
    let isi_polos = ambil(x0, y0);
    let tetap = kali(v[0].color.to_array(), isi_polos);

    for y in atas..bawah {
        let cy = y as f32 + 0.5;
        let a = sisi(p[0], p[2], cy);
        let b = if cy < p[1].0 { sisi(p[0], p[1], cy) } else { sisi(p[1], p[2], cy) };
        let (kiri, kanan) = (batas(a.min(b), klip[0], klip[2]), batas(a.max(b), klip[0], klip[2]));
        if kiri >= kanan {
            continue;
        }
        let baris = &mut k.isi[y * k.lebar + kiri..y * k.lebar + kanan];
        if polos && satu_warna {
            if tetap[3] == 255 {
                baris.fill(u32::from_be_bytes([0, tetap[0], tetap[1], tetap[2]]));
            } else if tetap != [0; 4] {
                baris.iter_mut().for_each(|d| timpa(d, tetap));
            }
            continue;
        }
        for (n, d) in baris.iter_mut().enumerate() {
            let cx = (kiri + n) as f32 + 0.5;
            let c = if satu_warna {
                v[0].color.to_array()
            } else {
                warna.map(|b| (b.awal + b.dx * cx + b.dy * cy + 0.5).clamp(0.0, 255.0) as u8)
            };
            let g = if polos { isi_polos } else { ambil(cx, cy) };
            let s = kali(c, g);
            if s != [0; 4] {
                timpa(d, s);
            }
        }
    }
}

#[cfg(test)]
mod tes {
    use super::*;
    use egui::{pos2, vec2};

    fn mesh(id: TextureId, r: Rect, warna: Color32) -> ClippedPrimitive {
        let mut m = Mesh::with_texture(id);
        m.add_rect_with_uv(r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), warna);
        ClippedPrimitive { clip_rect: Rect::from_min_size(pos2(0.0, 0.0), vec2(8.0, 6.0)), primitive: Primitive::Mesh(m) }
    }

    /// Dua segitiga satu kotak: tidak ada piksel yang terlewat atau dilukis dua kali
    #[test]
    fn kotak_tembus_pandang_rata() {
        let mut p = Pelukis::default();
        let id = TextureId::Managed(0);
        p.tekstur.insert(id, Tekstur { lebar: 1, tinggi: 1, isi: vec![Color32::WHITE] });
        for (a, b) in [((1.0, 1.0), (7.0, 5.0)), ((0.3, 0.7), (7.6, 5.2)), ((-3.0, -2.0), (20.0, 9.0))] {
            let mut isi = vec![0u32; 48];
            let r = Rect::from_min_max(pos2(a.0, a.1), pos2(b.0, b.1));
            let setengah = Color32::from_rgba_premultiplied(100, 50, 25, 128);
            p.lukis(&mut Kanvas { isi: &mut isi, lebar: 8, tinggi: 6 }, 1.0, &[mesh(id, r, setengah)]);
            for (i, d) in isi.iter().enumerate() {
                let c = pos2((i % 8) as f32 + 0.5, (i / 8) as f32 + 0.5);
                assert_eq!(*d, if r.contains(c) { 0x643219 } else { 0 }, "{r:?} {c:?}");
            }
        }
    }

    /// Gambar yang dilukis seukuran aslinya sama persis titik demi titik
    #[test]
    fn gambar_satu_banding_satu() {
        let mut p = Pelukis::default();
        let id = TextureId::Managed(5);
        let isi: Vec<Color32> = (0..48).map(|i| Color32::from_rgb(i * 5, 255 - i * 5, i)).collect();
        p.tekstur.insert(id, Tekstur { lebar: 8, tinggi: 6, isi: isi.clone() });
        let mut h = vec![0u32; 48];
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(8.0, 6.0));
        p.lukis(&mut Kanvas { isi: &mut h, lebar: 8, tinggi: 6 }, 1.0, &[mesh(id, r, Color32::WHITE)]);
        let harap: Vec<u32> = isi.iter().map(|c| u32::from_be_bytes([0, c.r(), c.g(), c.b()])).collect();
        assert_eq!(h, harap);
    }
}
