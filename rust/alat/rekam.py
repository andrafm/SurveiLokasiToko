"""Rekam jawaban server + hasil Python untuk satu titik -> rust/lokal/<nama>.json (acuan uji Rust).

  python rust/alat/rekam.py <nama> <lat,lon> <radius meter>
Tanpa jendela; cache pengguna tidak disentuh (LOCALAPPDATA dialihkan ke folder sementara).
"""
import datetime, json, os, queue, sys, tempfile, threading, urllib.parse, zipfile
nama, koor, radius = sys.argv[1], sys.argv[2], int(sys.argv[3])
os.environ["LOCALAPPDATA"] = tempfile.mkdtemp()
AKAR = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, AKAR)
from core import faktor, geo, lokasi, net, salin, wilayah   # noqa: E402
import app   # noqa: E402

rekam, kunci_r = {}, threading.Lock()
asli = net._minta


def kunci(url, body):
    u = urllib.parse.urlsplit(url)
    if u.path.endswith("/interpreter"):
        return "OVERPASS " + urllib.parse.parse_qs(body.decode())["data"][0]
    q = "&".join(f"{k}={v}" for k, v in sorted(urllib.parse.parse_qsl(u.query, keep_blank_values=True)))
    return f"{u.hostname}{u.path}?{q}"


def minta(method, url, body=None, headers=None, timeout=30):
    isi, akhir = asli(method, url, body, headers, timeout)
    with kunci_r:
        rekam.setdefault(kunci(url, body), isi.decode("utf-8", "replace"))
    return isi, akhir


net._minta = minta


class Tiruan:   # App tanpa jendela
    q = queue.Queue()
    _tampil = set()

    def _sekali(self, _k, fn):
        return fn()
    _tempat = app.App._tempat


lat, lon = geo.resolve_input(koor)
log_a = []
a = lokasi.analisa(lat, lon, log=log_a.append)
w = a["wilayah"]
kp = f"{w['no_prop']:02d}"
kk = f"{kp}.{w['no_kab']:02d}"
daftar = [wilayah.provinsi(), wilayah.kabupaten(kp), wilayah.kecamatan(kk), wilayah.kelurahan(w["kode_kec"])]
t = Tiruan()
t._tampil = {"k"}
zona, info, hf, nb, r = app.App._hitung_semua(t, lat, lon, radius, "k")
log_h = []
while not t.q.empty():
    x = t.q.get()
    if x[0] == "log":
        log_h.append(x[1])
titik = {"alamat": a["alamat"], "koordinat": f"{lat:.7f}, {lon:.7f}", "prov": "P", "kab": "K", "kec": "C", "kel": "L",
         "radius": "1 KM", "traffic": str(a["jalan"]["traffic"]), "speed": str(a["jalan"]["speed"]),
         "jalur": a["jalan"]["jalur"], "separator": a["jalan"]["separator"],
         "density_kec": a["penduduk"]["jumlah_penduduk"], "market_share": 1234, "type_perumahan": a["type_perumahan"]}
akses = {"BARAT": "MUDAH", "SELATAN": "SULIT", "UTARA": "MUDAH", "TIMUR": "MUDAH"}
kelas = a["jalan"]["kelas"]
fx = os.path.join(tempfile.mkdtemp(), "a.xlsx")
salin.ekspor_excel(fx, titik, zona, akses, hf, kelas, ["Sumber: uji <&>", "baris dua"])
with zipfile.ZipFile(fx) as z:
    xlsx = {n: z.read(n).decode() for n in z.namelist()}
hasil = {"analisa": a, "daftar": daftar, "zona": zona, "info": info, "faktor": hf, "bangunan": nb, "radius_pakai": r,
         "log_analisa": log_a, "log_hitung": log_h, "titik": titik, "akses": akses, "xlsx": xlsx,
         "tsv": {f"{n}{int(s)}": salin.tsv(b) for s in (False, True) for n, b in (
             ("titik", salin.baris_titik(titik, s)), ("ringkas", salin.baris_ringkas_zona(zona, akses, s)),
             ("faktor", salin.baris_faktor(hf, kelas, s)))}}
p = os.path.join(AKAR, "rust", "lokal", nama + ".json")
with open(p, "w", encoding="utf-8") as f:
    json.dump({"koor": koor, "lat": lat, "lon": lon, "radius": radius, "tanggal": datetime.date.today().isoformat(),
               "rekam": rekam, "hasil": hasil}, f, ensure_ascii=False)
print(nama, len(rekam), "permintaan;", info["ruas"], "ruas;", {k: len(v) for k, v in hf.items()})
