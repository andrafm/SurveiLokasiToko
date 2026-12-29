//! Hasil Rust harus sama dengan hasil Python pada jawaban server yang sama.
//! Rekaman ada di `lokal/*.json` (dibuat `alat/rekam.py`, tidak ikut git).
use crate::density::Zona;
use crate::{faktor, geo, lokasi, net, proses::Mesin, salin, wilayah};
use serde_json::{json, Value};
use std::sync::Mutex;

fn daftar(v: &Value) -> wilayah::Daftar {
    serde_json::from_value(v.clone()).expect("daftar")
}

fn uji(berkas: &std::path::Path) -> Result<(), String> {
    let d: Value = serde_json::from_slice(&std::fs::read(berkas).expect("baca")).expect("json");
    let nama = berkas.file_stem().expect("nama").to_string_lossy().into_owned();
    let h = &d["hasil"];
    let mut beda: Vec<String> = vec![];
    let mut cek = |apa: &str, a: Value, b: &Value| {
        if a != *b {
            beda.push(format!("{nama} {apa}:\n   rust   {a}\n   python {b}"));
        }
    };
    {
        let mut isi = net::kunci(&net::rekaman::ISI);
        for (k, v) in d["rekam"].as_object().expect("rekam") {
            isi.insert(k.clone(), v.as_str().expect("teks").into());
        }
    }
    let (lat, lon) = geo::resolve_input(d["koor"].as_str().expect("koor"))?;
    cek("koordinat", json!([lat, lon]), &json!([d["lat"], d["lon"]]));

    // ---- analisa
    let a = lokasi::analisa(lat, lon, &|_| {})?;
    let (pa, w) = (&h["analisa"], &a.wilayah);
    let j = &a.jalan;
    cek("alamat", json!(a.alamat), &pa["alamat"]);
    cek("type", json!([a.type_perumahan, a.alasan_type]), &json!([pa["type_perumahan"], pa["alasan_type"]]));
    cek(
        "jalan",
        json!({"nama": j.nama, "kelas": j.kelas, "traffic": j.traffic, "speed": j.speed, "jalur": j.jalur,
               "separator": j.separator, "sumber": j.sumber, "alasan": j.alasan}),
        &pa["jalan"],
    );
    let mut p = a.penduduk.clone();
    p["diambil"] = pa["penduduk"]["diambil"].clone();
    cek("penduduk", p, &pa["penduduk"]);
    let pw = &pa["wilayah"];
    cek(
        "wilayah",
        json!([w.no, w.prop, w.kab, w.kec, w.kel, w.kode_kec, w.kode_kel]),
        &json!([[pw["no_prop"], pw["no_kab"], pw["no_kec"]], pw["nama_prop"], pw["nama_kab"], pw["nama_kec"],
                pw["nama_kel"], pw["kode_kec"], pw["kode_kel"]]),
    );
    let (kab, kec) = (&w.kode_kec[..2], &w.kode_kec[..5]);
    let l = [wilayah::provinsi(), wilayah::kabupaten(kab), wilayah::kecamatan(kec), wilayah::kelurahan(&w.kode_kec)];
    for (i, l) in l.into_iter().enumerate() {
        cek("daftar", json!(l?), &json!(daftar(&h["daftar"][i])));
    }

    // ---- density + faktor
    let log = Mutex::new(vec![]);
    let t = std::time::Instant::now();
    let r = Mesin::default().hitung(
        lat, lon, d["radius"].as_i64().expect("radius"), &|s| net::kunci(&log).push(s), &|_| {},
    )?;
    eprintln!("{nama}: hitung {:.2} s, {} ruas", t.elapsed().as_secs_f32(), r.info.ruas);
    // pesan "server sibuk" tergantung server mana yang dicoba lebih dulu, bukan hasil hitungan
    let mut lama = h["log_hitung"].clone();
    lama.as_array_mut().expect("log").retain(|s| !s.as_str().is_some_and(|s| s.contains("sibuk")));
    cek("log", json!(*net::kunci(&log)), &lama);
    cek("radius", json!([r.radius, r.bangunan]), &json!([h["radius_pakai"], h["bangunan"]]));
    let zona = |z: &Zona| {
        json!({"rows": z.rows, "density": z.density, "market": z.market, "bangunan": z.bangunan,
               "jumlah_jalan_asli": z.jumlah_jalan_asli})
    };
    for (i, z) in geo::ZONA.iter().enumerate() {
        cek(z, zona(&r.zona[i]), &h["zona"][z]);
    }
    let i = &r.info;
    cek(
        "info",
        json!([i.bangunan, i.ruas, i.ruas_bernama, i.ruas_digabung, i.porsi_gang, i.jalan_depan, i.kelas_jalan_saran]),
        &json!(["bangunan", "ruas", "ruas_bernama", "ruas_digabung", "porsi_gang", "jalan_depan", "kelas_jalan_saran"]
            .map(|k| h["info"][k].clone())),
    );
    for (k, _, _) in faktor::STRUKTUR.iter().flat_map(|g| g.2) {
        cek(k, json!(r.faktor[k]), &h["faktor"][k]);
    }

    // ---- salin + Excel
    let s = |k: &str| h["titik"][k].as_str().unwrap_or("").to_string();
    let titik = salin::Titik {
        alamat: s("alamat"),
        koordinat: s("koordinat"),
        prov: s("prov"),
        kab: s("kab"),
        kec: s("kec"),
        kel: s("kel"),
        radius: s("radius"),
        traffic: s("traffic"),
        speed: s("speed"),
        jalur: s("jalur"),
        separator: s("separator"),
        density_kec: h["titik"]["density_kec"].as_i64().unwrap_or(0),
        market_share: h["titik"]["market_share"].as_i64().unwrap_or(0),
        type_perumahan: s("type_perumahan"),
    };
    let akses = ["MUDAH", "SULIT", "MUDAH", "MUDAH"];
    for n in [0, 1] {
        let sat = n == 1;
        for (k, b) in [
            ("titik", salin::baris_titik(&titik, sat)),
            ("ringkas", salin::baris_ringkas_zona(&r.zona, &akses, sat)),
            ("faktor", salin::baris_faktor(&r.faktor, j.kelas, sat)),
        ] {
            cek(k, json!(salin::tsv(&b)), &h["tsv"][format!("{k}{n}")]);
        }
    }
    let sumber = ["Sumber: uji <&>".to_string(), "baris dua".into()];
    let x = salin::ekspor_excel(&titik, &r.zona, &akses, &r.faktor, j.kelas, &sumber);
    for (n, isi) in buka_zip(&x) {
        cek(&n, json!(isi), &h["xlsx"][&n]);
    }
    if beda.is_empty() { Ok(()) } else { Err(beda.join("\n")) }
}

/// Baca balik arsip buatan `xlsx::zip` lewat daftar pusatnya
fn buka_zip(b: &[u8]) -> Vec<(String, String)> {
    let u = |i: usize, n: usize| (0..n).fold(0usize, |a, k| a | (b[i + k] as usize) << (8 * k));
    let akhir = b.len() - 22;
    let mut p = u(akhir + 16, 4);
    (0..u(akhir + 10, 2))
        .map(|_| {
            let (n, padat, awal) = (u(p + 28, 2), u(p + 20, 4), u(p + 42, 4));
            let nama = String::from_utf8_lossy(&b[p + 46..p + 46 + n]).into_owned();
            p += 46 + n;
            let isi = &b[awal + 30 + n..awal + 30 + n + padat];
            let mut s = String::new();
            let mut d = flate2::read::DeflateDecoder::new(isi);
            std::io::Read::read_to_string(&mut d, &mut s).expect("deflate");
            (nama, s)
        })
        .collect()
}

#[test]
fn sama_dengan_python() {
    let d = concat!(env!("CARGO_MANIFEST_DIR"), "/lokal");
    let mut n = 0;
    let mut gagal = vec![];
    for f in std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()) {
        if f.extension().is_some_and(|e| e == "json") {
            n += 1;
            gagal.extend(uji(&f).err());
        }
    }
    eprintln!("{n} rekaman diuji");
    assert!(gagal.is_empty(), "{}", gagal.join("\n"));
}
