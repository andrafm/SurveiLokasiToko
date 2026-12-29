# Peta kode

| Rust | Asal Python | Isi |
|---|---|---|
| `src/lokasi.rs` | `core/` | analisa satu titik: alamat, wilayah, penduduk, jalan, perumahan |
| `src/density.rs` | `core/density.py` | hunian per jalan per zona |
| `src/faktor.rs`, `pola_faktor.rs` | `core/faktor.py` | klasifikasi tempat usaha (pola dibangkitkan `alat/pola.py`) |
| `src/proses.rs` | `app.py` | density + faktor sekali hitung, dipakai bersama proses latar |
| `src/esri.rs`, `osm.rs`, `penduduk.rs`, `wilayah.rs` | `core/` | sumber data |
| `src/net.rs` | `core/net.py` | HTTP, cache, pengaturan |
| `src/salin.rs`, `xlsx.rs` | `core/salin.py`, `core/xlsx.py` | teks salinan dan Excel |
| `src/pycompat.rs` | - | perilaku Python: regex, urutan set, float |
| `src/gui/mod.rs`, `tampilan.rs`, `pilih.rs`, `tema.rs` | `app.py`, `core/tema.py` | keadaan, layar, tema |
| `src/gui/jendela.rs`, `lukis.rs`, `windows.rs` | - | jendela, pelukis CPU, panggilan Windows |
| `src/uji_rekaman.rs`, `src/gui/uji_layar.rs` | - | uji sama dengan Python, uji layar |

Tanpa jendela: `SurveiLokasiToko.exe --uji "-7.2575, 112.7521" [radius]` mencetak hasil JSON.
`SURVEI_LACAK=1` mencetak waktu tiap permintaan.
