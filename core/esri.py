"""ArcGIS World Geocoding (gratis tanpa API key).

Server Esri hanya melayani sekitar 2 permintaan/detik per komputer; lebih dari itu permintaan
menjadi lambat lalu ditolak (HTTP 503). Karena itu semua permintaan lewat _minta():
maksimal 4 bersamaan, dicoba ulang bila ditolak, dan hasilnya disimpan ke cache disk.
"""
import random
import threading
import time
from concurrent.futures import ThreadPoolExecutor

from . import geo, net

GC = "https://geocode.arcgis.com/arcgis/rest/services/World/GeocodeServer"
BERSAMAAN = 4                 # permintaan sekaligus (lebih banyak tidak lebih cepat, malah ditolak)
CACHE_JALAN = "esri_jalan.json"
UMUR_JALAN = 30 * 86400       # nama jalan jarang berubah
CACHE_TEMPAT = "esri_tempat.json"
UMUR_TEMPAT = 7 * 86400       # tempat usaha: simpan seminggu
MAKS_TEMPAT = 60              # lokasi terakhir yang disimpan

_sem = threading.BoundedSemaphore(BERSAMAAN)
_kunci = threading.Lock()


def _minta(path, params, timeout=25, coba=4):
    """GET JSON ke Esri dengan batas bersamaan + coba ulang (503 / timeout)."""
    last = None
    for i in range(coba):
        with _sem:
            try:
                return net.get_json(GC + path, params, timeout=timeout, retries=0)
            except ConnectionError as e:
                last = e
        time.sleep(1.0 * (i + 1) + random.random())
    raise ConnectionError(last)


# ------------------------------------------------------------------ cache disk
_cj = None   # {"lat,lon": [nama, y, x, waktu]}


def _cache_jalan():
    global _cj
    with _kunci:
        if _cj is None:
            d = net.cache_read(CACHE_JALAN) or {}
            batas = time.time() - UMUR_JALAN
            _cj = {k: v for k, v in d.items() if isinstance(v, list) and len(v) == 4 and v[3] > batas}
        return _cj


def simpan_cache():
    """Tulis cache nama jalan ke disk (dipanggil sesudah satu proses)."""
    with _kunci:
        if _cj is not None:
            try:
                net.cache_write(CACHE_JALAN, _cj)
            except OSError:
                pass


def nama_jalan(lat, lon):
    """Nama jalan terdekat dari titik dan lokasinya, atau ('', None)."""
    c = _cache_jalan()
    k = f"{lat:.5f},{lon:.5f}"
    v = c.get(k)
    if v is None:
        try:
            nm, loc = _nama_jalan(lat, lon)
        except ConnectionError:
            return "", None          # gagal jaringan: jangan disimpan, coba lagi lain kali
        v = [nm, loc[0] if loc else None, loc[1] if loc else None, time.time()]
        with _kunci:
            c[k] = v
    return (v[0], (v[1], v[2])) if v[0] and v[1] is not None else ("", None)


def _nama_jalan(lat, lon):
    d = _minta("/reverseGeocode", {"f": "json", "location": f"{lon},{lat}",
                                   "featureTypes": "StreetAddress,StreetName", "langCode": "id"}, timeout=20)
    a = d.get("address") or {}
    loc = d.get("location") or {}
    nm = (a.get("Address") or "").strip()
    if nm and "x" in loc:
        return nm, (loc["y"], loc["x"])
    return "", None


def banyak_nama_jalan(titik, workers=BERSAMAAN + 2, progress=None):
    """titik: list (lat, lon). Kembalikan list hasil nama_jalan, urutan sama."""
    out = [None] * len(titik)

    def job(i):
        out[i] = nama_jalan(*titik[i])
        if progress:
            progress()

    with ThreadPoolExecutor(workers) as ex:
        list(ex.map(job, range(len(titik))))
    simpan_cache()
    return out


def _cari(lat, lon, radius_m, category=None, text=None, keras=False):
    """Cari tempat. keras=True: kegagalan jaringan dilempar (supaya hasil tidak disimpan setengah)."""
    x1, y1, x2, y2 = geo.bbox(lat, lon, radius_m)
    p = {"f": "json", "location": f"{lon},{lat}", "searchExtent": f"{x1},{y1},{x2},{y2}",
         "maxLocations": 50, "outFields": "PlaceName,Type,Place_addr,StName,Nbrhd,City,Subregion", "langCode": "id"}
    if category:
        p["category"] = category
    if text:
        p["singleLine"] = text
        p["category"] = "POI"
    try:
        d = _minta("/findAddressCandidates", p, timeout=30)
    except ConnectionError:
        if keras:
            raise
        return []
    res = []
    for c in d.get("candidates", []):
        at = c.get("attributes", {})
        nm = (at.get("PlaceName") or c.get("address") or "").strip()
        loc = c.get("location") or {}
        if not nm or "x" not in loc:
            continue
        dist = geo.dist_m(lat, lon, loc["y"], loc["x"])
        if dist <= radius_m:
            res.append({"name": nm, "type": at.get("Type", ""), "addr": at.get("Place_addr", ""),
                        "jalan": at.get("StName") or "", "desa": at.get("Nbrhd") or "",
                        "kec": at.get("City") or "", "kota": at.get("Subregion") or "",
                        "lat": loc["y"], "lon": loc["x"], "dist": dist, "src": "Esri"})
    return res


# Dipilih dari uji 4 lokasi (Malang, Surabaya, Kencong, Sidoarjo): pencarian yang tidak pernah
# menambah tempat baru dibuang supaya proses lebih cepat (Esri ±2 permintaan/detik).
KATEGORI = ["Gas Station", "Bank", "Convenience Store", "Grocery", "Auto Maintenance", "Motorcycle Shop",
            "Auto Dealership", "Government Office", "Police Station", "Military Base", "Court House",
            "Post Office", "School", "College", "University", "Business Facility", "Warehouse"]
KATA = ["Pertamina", "AHASS", "Yamaha", "Suzuki Motor", "Bengkel Motor", "Variasi Motor", "Alfamart",
        "BRI", "BNI", "Bank Mandiri", "BTN", "Puskesmas", "SMK", "JNE", "J&T", "SiCepat", "Lion Parcel",
        "Kantor Pos", "Adira", "Pegadaian"]


_MEMO_ALAMAT = {}


def alamat(lat, lon):
    """Jalan, desa, kecamatan, kota dari titik (reverse geocode, di-memo)."""
    k = (round(lat, 5), round(lon, 5))
    if k not in _MEMO_ALAMAT:
        try:
            a = _minta("/reverseGeocode", {"f": "json", "location": f"{lon},{lat}", "langCode": "id"},
                       timeout=20).get("address") or {}
        except ConnectionError:
            a = {}
        _MEMO_ALAMAT[k] = {"jalan": a.get("Address") or "", "desa": a.get("Neighborhood") or "",
                           "kec": a.get("City") or "", "kota": a.get("Subregion") or ""}
    return _MEMO_ALAMAT[k]


_memo_tempat = {}


def tempat_sekitar(lat, lon, radius_m=1000, workers=BERSAMAAN + 2, progress=None):
    """Semua tempat usaha sekitar titik (kategori + kata kunci). Di-cache per lokasi selama 7 hari."""
    kunci = f"{lat:.5f},{lon:.5f},{int(radius_m)}"
    if kunci in _memo_tempat:
        return _memo_tempat[kunci]
    cache = net.cache_read(CACHE_TEMPAT) or {}
    v = cache.get(kunci)
    if v and time.time() - v.get("t", 0) < UMUR_TEMPAT:
        _memo_tempat[kunci] = v["data"]
        return v["data"]

    jobs = [("c", k) for k in KATEGORI] + [("t", k) for k in KATA]
    out, gagal = [], [0]

    def run(j):
        try:
            r = _cari(lat, lon, radius_m, category=j[1], keras=True) if j[0] == "c" \
                else _cari(lat, lon, radius_m, text=j[1], keras=True)
        except ConnectionError:
            gagal[0] += 1
            r = []
        if progress:
            progress()
        return r

    with ThreadPoolExecutor(workers) as ex:
        for r in ex.map(run, jobs):
            out.extend(r)
    _memo_tempat[kunci] = out
    if not gagal[0]:      # hanya hasil lengkap yang disimpan ke disk
        batas = time.time() - UMUR_TEMPAT
        cache = {k: x for k, x in (net.cache_read(CACHE_TEMPAT) or {}).items() if x.get("t", 0) > batas}
        cache[kunci] = {"t": time.time(), "data": out}
        if len(cache) > MAKS_TEMPAT:
            cache = dict(sorted(cache.items(), key=lambda kv: kv[1]["t"])[-MAKS_TEMPAT:])
        try:
            net.cache_write(CACHE_TEMPAT, cache)
        except OSError:
            pass
    return out
