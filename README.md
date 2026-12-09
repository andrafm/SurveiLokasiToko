# Survei Lokasi Toko

Aplikasi desktop Windows (Python/Tkinter) untuk survei calon lokasi toko:
ambil koordinat dari link Google Maps, deteksi wilayah, hitung density / kepadatan penduduk
per zona, dan cari faktor / market pendukung di radius 500 m (data Esri + OpenStreetMap).

## Unduh

Ambil `SurveiLokasiToko.exe` di halaman **Releases**: satu file, tanpa perlu memasang Python.
Cara pakai lengkap ada di [PANDUAN.txt](PANDUAN.txt).

## Menjalankan dari kode

Butuh Python 3.10+ (tanpa library tambahan). Klik dua kali `JALANKAN.bat` atau:

    python app.py

## Build exe

    pip install nuitka zstandard ordered-set
    tools\build_exe.bat

Hasilnya `Portable\SurveiLokasiToko.exe`.

(c) 2026 AndraFM
