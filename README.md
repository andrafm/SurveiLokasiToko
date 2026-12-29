<div align="center">

<img src="assets/ikon.png" width="96" alt="Ikon Survei Lokasi Toko">

# Survei Lokasi Toko

**Survei calon lokasi toko dalam hitungan menit, cukup dari satu titik koordinat.**

Density penduduk per zona · faktor & market pendukung · ekspor Excel siap lapor

[![Unduh](https://img.shields.io/github/v/release/andrafm/SurveiLokasiToko?label=Unduh%20exe&style=for-the-badge&color=3b82f6)](https://github.com/andrafm/SurveiLokasiToko/releases/latest)
![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=for-the-badge&logo=windows)
![Ukuran](https://img.shields.io/badge/ukuran-7%2C3%20MB-22c55e?style=for-the-badge)

<img src="docs/1_titik_lokasi.png" alt="Tampilan utama Survei Lokasi Toko" width="900">

</div>

---

## ✨ Fitur

| | |
|---|---|
| 📍 **Ambil koordinat otomatis** | Tempel link Google Maps atau koordinat, aplikasi mendeteksi alamat, provinsi, kota, kecamatan, dan kelurahan. |
| 🛣️ **Kriteria jalan** | Kelas jalan, jalur depan toko, separator & U-turn, serta estimasi traffic dan kecepatan motor. |
| 👥 **Density penduduk per zona** | Daftar jalan & gang di zona Barat, Selatan, Utara, Timur beserta jumlah hunian, density, dan market density. |
| 🏪 **Faktor / market pendukung** | Bengkel, SPBU, minimarket, bank, kantor pemerintahan, sekolah, perkantoran, pabrik, dan gudang dalam radius 500 m. |
| 🗺️ **Peta lokasi & zona** | Peta gelap dengan lingkaran radius dan pembagian zona. |
| 📊 **Ekspor Excel & salin cepat** | Ekspor ke .xlsx dengan format formulir, atau salin per bagian lalu tempel di Excel. |
| ⚡ **Ringan & cepat** | Ditulis dengan Rust: jendela terbuka seketika dan memori kecil. Perhitungan berjalan di latar belakang sejak koordinat diambil, dan hasilnya disimpan di cache. |
| 💼 **Portabel** | Satu file .exe, tanpa instalasi dan tanpa Python. |

---

## 🚀 Mulai cepat

1. **Unduh** `SurveiLokasiToko.exe` dari halaman [Releases](https://github.com/andrafm/SurveiLokasiToko/releases/latest), lalu klik dua kali.
   > Kalau muncul peringatan SmartScreen, klik **More info → Run anyway** (exe belum bertanda tangan digital).
2. **Tempel** link Google Maps atau koordinat (mis. `-7.9826, 112.6308`) lalu klik **Ambil Koordinat dan Deteksi Wilayah**.
3. **Periksa** alamat, wilayah, dan kriteria jalan. Semua isian boleh dikoreksi.
4. Pilih **Radius density** lalu klik **▶ Proses Density + Faktor Pendukung**.
5. Lihat hasilnya di tab **Density** dan **Faktor**, lalu klik **Export Excel**.

> 💡 **Tips:** setelah *Ambil Koordinat*, perhitungan langsung jalan di latar belakang.
> Kalau Anda memeriksa isian dulu ±1–2 menit sebelum klik **Proses**, hasil keluar dalam beberapa detik.
> Lokasi yang pernah diproses juga keluar dalam beberapa detik.

---

## 📸 Tampilan

### Density / Kepadatan Penduduk
Jalan dan gang di tiap zona beserta jumlah hunian. Klik sel lalu **Ctrl+C** untuk menyalin, klik dua kali untuk mengubah.

<img src="docs/2_density.png" alt="Tab Density" width="900">

### Faktor / Market Pendukung
Tempat usaha dan fasilitas di sekitar lokasi (0–6 nama per butir). Klik dua kali butir untuk mengubah daftarnya.

<img src="docs/3_faktor.png" alt="Tab Faktor Pendukung" width="900">

### Export Excel
Pilih folder dan nama file, lalu langsung **Buka di Excel** atau **Tampilkan di Folder**.

<img src="docs/4_export.png" alt="Jendela export selesai" width="390">

---

## 📝 Panduan singkat

<details>
<summary><b>Tab Titik Lokasi & Kriteria</b></summary>

- **Lokasi Baru** (kanan atas) mengosongkan semua isian.
- **Buka Maps** membuka titik di Google Maps untuk dicek.
- Traffic & speed adalah **estimasi** dari kelas jalan dan kepadatan; ganti dengan hitungan lapangan bila ada.
- **Salin Titik Lokasi & Kriteria** menyalin semua isian untuk ditempel di Excel. Centang *Salin dengan satuan* bila ingin ada "Unit/Toko".
</details>

<details>
<summary><b>Tab Density</b></summary>

- Jalan bernama ditaruh di atas, gang di bawah.
- **Salin jalan / Salin unit** di kepala zona menyalin satu kolom.
- Ubah **Akses transportasi** (MUDAH / SULIT): market density = density × 75% (mudah) atau 50% (sulit).
- **+ tambah jalan** untuk menambah baris secara manual.
</details>

<details>
<summary><b>Tab Faktor / Market Pendukung</b></summary>

- **Kelas Jalan** terisi otomatis dari jalan depan toko dan bisa diganti.
- Klik dua kali sebuah butir untuk mengubah daftar nama (satu nama per baris, maksimal 6).
- **Salin Faktor Pendukung** dan **Export Excel** memakai penomoran formulir (VII.II, a., b., …).
</details>

<details>
<summary><b>Penyimpanan data</b></summary>

- Cache disimpan di `%LOCALAPPDATA%\SurveiLokasiToko\cache` (nama jalan & alamat 30 hari, tempat usaha & data OpenStreetMap 7 hari).
- Cache boleh dihapus kapan saja; akan terisi lagi otomatis.
- Folder export terakhir diingat untuk export berikutnya.
</details>

Panduan lengkap ada di [PANDUAN.txt](PANDUAN.txt).

---

## 🗂️ Sumber data

- **Esri World Geocoding**: nama jalan, alamat, dan tempat usaha
- **OpenStreetMap** (Overpass): bangunan, jalan, dan fasilitas
- **Dukcapil Kemendagri**: jumlah penduduk per kecamatan
- **HERE** (via Kemendagri): kelas jalan

> ⚠️ Hasil adalah data peta, bukan survei lapangan. Periksa dan koreksi sebelum dipakai.

---

## 🛠️ Untuk pengembang

<details>
<summary>Menjalankan dari kode & build exe</summary>

Butuh [Rust](https://rustup.rs) di Windows.

```bat
cd rust
cargo test
cargo build --release
```

Hasilnya `rust\target\release\SurveiLokasiToko.exe`. Susunan kode ada di [rust/MAP.md](rust/MAP.md), alasan keputusannya di [rust/DECISIONS.md](rust/DECISIONS.md).

Versi lama (Python, v1.1.1) tetap disimpan di `app.py` dan `core/` sebagai acuan hitungan: `python app.py`.
</details>

---

<div align="center">

Dibuat oleh **AndraFM** · © 2026

</div>
