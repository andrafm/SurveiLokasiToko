# Keputusan port ke Rust (v2.0.0)

Kode Python (`app.py`, `core/`) tetap disimpan sebagai acuan; rilis v1.1.1 tetap tersedia.

1. **Semua fitur dibawa, perilaku tidak diubah.** Tiga tab, peta, Salin, Export Excel, ubah
   butir, proses latar. Kelemahan data yang sudah ada (mis. "TK Permata Bunda" terbaca sebagai
   bank) ikut terbawa; perbaikannya dikerjakan terpisah.
2. **Tampilan memakai egui, digambar oleh CPU.** Rencana awal eframe + OpenGL diganti: driver
   OpenGL Intel saja memakan ±65 MB RAM (total 108 MB, versi Python 36 MB). `gui/lukis.rs`
   melukis segitiga egui ke memori, `gui/jendela.rs` menampilkannya lewat winit + softbuffer.
   Bonus: tidak butuh OpenGL, jadi tidak tergantung driver kartu grafis.
3. **Hasil harus sama persis dengan Python** pada jawaban server yang sama: density, faktor, teks
   salinan, isi Excel. Koordinat/jarak boleh beda 1e-9. Dibuktikan `src/uji_rekaman.rs` dengan
   rekaman 6 lokasi di `lokal/` (tidak ikut repo; buat dengan `alat/rekam.py`).
4. **Folder cache dan `pengaturan.json` sama** dengan versi Python. Tambahan: `osm_*.gz` (jawaban
   OpenStreetMap, 7 hari, maksimal 20 berkas) dan `esri_alamat.json` (alamat, 30 hari).
5. **Rust ada di `rust/`**, satu crate: pustaka `survei` + program `SurveiLokasiToko`.
6. **Rilis v2.0.0 lewat GitHub Release**, satu exe portabel.

## Beda yang disengaja dari Python

- Urutan server Overpass: yang terakhir berhasil dicoba dulu, `openstreetmap.fr` paling akhir.
- GET yang tidak dijawab dalam 6 detik dikirim sekali lagi; jawaban pertama yang dipakai (server
  Dukcapil pernah menggantung ±30 detik).
- Alamat IP server dipilih sekali lewat adu cepat; info layer Dukcapil diambil bersamaan.
- Perhitungan latar mulai begitu koordinat terbaca, tidak menunggu analisa selesai.
- User-Agent `SurveiLokasi/2.0`. Gambar peta di memori 6 buah (Python 12).
- Proses pertama di lokasi baru tetap ±1-2 menit: Esri membatasi ±1,5-2 permintaan/detik,
  dan jumlah pencarian tergantung lokasi (Surabaya ±90, Malang ±130).

## Regex

Kelas huruf Unicode yang tersalin ke tiap `\b` memakan ±100 MB. `pycompat.rs` memakai kelas ASCII
kecil dan `\b` bawaan, dan mengganti huruf non-ASCII dengan wakil sejenis. Saat uji, `is_match` membandingkannya
dengan regex Unicode penuh. Syarat: pola di kode hanya ASCII dan tanpa rujukan balik.
