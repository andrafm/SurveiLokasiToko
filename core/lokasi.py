"""Analisa satu titik toko: alamat, wilayah, penduduk, kriteria jalan & type perumahan.

Dipanggil oleh tombol "Ambil Koordinat dan Deteksi Wilayah".

Kriteria jalan:
- Data ruas jalan dari HERE (GIS Kemendagri); kalau tidak ada dalam 80 m dipakai OpenStreetMap.
- Traffic & speed = ESTIMASI dari kelas jalan, jumlah lajur, jalan 2 jalur terpisah, kepadatan penduduk
  kecamatan dan kerapatan jaringan jalan sekitar 300 m (bukan hitungan lapangan).
- Separator: jalan 2 jalur terpisah (dua ruas satu arah yang berlawanan). U-Turn: ada penghubung
  antar jalur dalam 100 m dari toko.
- Jalur: tanpa separator -> Hilir Mudik; ber-separator + ramai + ada U-Turn -> Hilir Mudik;
  selain itu arus di sisi toko menuju pusat kota/kabupaten -> Berangkat, menjauh -> Pulang.
"""
import math
import re

from . import density, esri, geo, net, osm, penduduk

HERE_URL = "https://gis.dukcapil.kemendagri.go.id/arcgis/rest/services/Jalan_baru/MapServer/2/query"
HERE_FIELDS = "st_name,func_class,speed_cat,fr_spd_lim,to_spd_lim,lane_cat,dir_travel,multidigit,ref_in_id,nref_in_id"

KELAS = {1: "Jalan Utama", 2: "Jalan Utama", 3: "Sub Jalan Utama", 4: "Jalan Alternatif", 5: "Jalan Alternatif"}
TRAFFIC_DASAR = {1: 320, 2: 250, 3: 180, 4: 115, 5: 55}    # motor / 5 menit di jalan "rata-rata"
SPEED_DASAR = {1: 70, 2: 65, 3: 60, 4: 50, 5: 45, 6: 40, 7: 30, 8: 20}  # km/jam per kategori kecepatan HERE
FAKTOR_LAJUR = {1: 1.0, 2: 1.3, 3: 1.6}
JARAK_UTURN = 100      # meter: lebih jauh dari ini dianggap tidak ada U-Turn
RAMAI = 250            # motor / 5 menit: jalan ber-separator seramai ini bisa dianggap Hilir Mudik

KOMERSIL = re.compile(r"(cluster|residen|regency|town ?house|garden|estate|hills|park|city|mansion|village|graha|citra|"
                      r"royal|grand|green|valley|land)", re.I)


def _batas(x, lo, hi):
    return max(lo, min(hi, x))


def _bulat5(x):
    return int(5 * round(x / 5.0))


# ------------------------------------------------------------------ ruas jalan
def _ruas(name, fc, sc, lim, lajur, arah, kembar, nodes, xy, src):
    """Ruas jalan seragam (HERE / OSM) + jarak ke toko dan arah gerak kendaraan di titik terdekat."""
    best, vek = 1e9, (1.0, 0.0)
    for (ax, ay), (bx, by) in zip(xy, xy[1:]):
        d = density._d_seg(0, 0, ax, ay, bx, by)
        if d < best:
            L = math.hypot(bx - ax, by - ay) or 1.0
            best, vek = d, ((bx - ax) / L, (by - ay) / L)
    if arah == "T":                  # arah gerak berlawanan dengan urutan titik
        vek = (-vek[0], -vek[1])
    panjang = sum(math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(xy, xy[1:]))
    return {"name": name, "fc": fc, "sc": sc, "lim": lim, "lajur": lajur, "arah": arah, "kembar": kembar,
            "nodes": set(n for n in nodes if n), "xy": xy, "jarak": best, "vek": vek, "panjang": panjang, "src": src}


def _here(lat, lon, radius):
    d = net.get_json(HERE_URL, {
        "geometry": f"{lon},{lat}", "geometryType": "esriGeometryPoint", "inSR": "4326", "outSR": "4326",
        "distance": radius, "units": "esriSRUnit_Meter", "spatialRel": "esriSpatialRelIntersects",
        "outFields": HERE_FIELDS, "returnGeometry": "true", "f": "json"}, timeout=40, retries=1)
    P = geo.LocalProj(lat, lon)
    out = []
    for f in d.get("features", []):
        a = f["attributes"]
        paths = f.get("geometry", {}).get("paths", [])
        if not paths or len(paths[0]) < 2:
            continue
        xy = [P.xy(p[1], p[0]) for p in paths[0]]
        out.append(_ruas((a.get("st_name") or "").strip(), int(a.get("func_class") or 5), int(a.get("speed_cat") or 7),
                         int(a.get("fr_spd_lim") or a.get("to_spd_lim") or 0), int(a.get("lane_cat") or 1),
                         a.get("dir_travel") or "B", a.get("multidigit") == "Y",
                         [a.get("ref_in_id"), a.get("nref_in_id")], xy, "HERE"))
    return out


def _here_jumlah(lat, lon, radius):
    try:
        d = net.get_json(HERE_URL, {
            "geometry": f"{lon},{lat}", "geometryType": "esriGeometryPoint", "inSR": "4326", "distance": radius,
            "units": "esriSRUnit_Meter", "spatialRel": "esriSpatialRelIntersects", "returnCountOnly": "true",
            "f": "json"}, timeout=30, retries=1)
        return int(d.get("count") or 0)
    except Exception:
        return 0


OSM_FC = {"motorway": 1, "trunk": 1, "primary": 2, "secondary": 3, "tertiary": 4}
OSM_SC = {"motorway": 3, "trunk": 5, "primary": 6, "secondary": 6, "tertiary": 7}


def _osm(lat, lon, radius):
    q = (f'[out:json][timeout:25];way(around:{radius},{lat},{lon})["highway"~"^(motorway|trunk|primary|secondary|'
         f'tertiary|unclassified|residential|living_street|service|road)(_link)?$"];out body geom;')
    d = osm.overpass(q, log=lambda *_: None)
    P = geo.LocalProj(lat, lon)
    out = []
    for w in d.get("elements", []):
        geom, tg = w.get("geometry") or [], w.get("tags", {})
        if len(geom) < 2:
            continue
        hw = tg.get("highway", "").replace("_link", "")
        ow = tg.get("oneway", "no")
        arah = "F" if ow in ("yes", "1", "true") else "T" if ow == "-1" else "B"
        try:
            lanes = int(str(tg.get("lanes", "0")).split(";")[0])
        except ValueError:
            lanes = 0
        per_arah = lanes if arah != "B" else lanes / 2.0
        lajur = 3 if per_arah >= 4 else 2 if per_arah >= 2 else 1
        try:
            lim = int(re.sub(r"\D", "", tg.get("maxspeed", "")) or 0)
        except ValueError:
            lim = 0
        xy = [P.xy(g["lat"], g["lon"]) for g in geom]
        out.append(_ruas(tg.get("name", ""), OSM_FC.get(hw, 5), OSM_SC.get(hw, 8 if hw == "service" else 7), lim, lajur,
                         arah, tg.get("dual_carriageway") == "yes", w.get("nodes", []), xy, "OpenStreetMap"))
    return out


def _depan(ruas):
    """Ruas di depan toko: jalan bernama & lebih besar dalam 40 m didahulukan, kalau tidak ada yang terdekat."""
    dekat = [s for s in ruas if s["jarak"] <= 40]
    if dekat:
        return min(dekat, key=lambda s: (s["name"] == "", s["fc"], s["jarak"]))
    sisa = [s for s in ruas if s["jarak"] <= 80]
    return min(sisa, key=lambda s: s["jarak"]) if sisa else None


def _dot(a, b):
    return a[0] * b[0] + a[1] * b[1]


def _sama_jalan(a, b):
    return (a["name"] and a["name"] == b["name"]) or (not a["name"] and not b["name"])


def _separator(depan, ruas):
    """Cek jalan 2 jalur terpisah + U-Turn dalam JARAK_UTURN. Hasil: (dua_jalur, jarak_uturn atau None)."""
    if depan["arah"] == "B":
        return False, None
    sejalur = [s for s in ruas if s["arah"] != "B" and _sama_jalan(s, depan) and _dot(s["vek"], depan["vek"]) > 0.5]
    seberang = [s for s in ruas if s["arah"] != "B" and _sama_jalan(s, depan) and _dot(s["vek"], depan["vek"]) < -0.5
                and s["jarak"] <= depan["jarak"] + 80]
    if not seberang:
        return False, None   # jalan satu arah biasa
    na = set().union(*(s["nodes"] for s in sejalur)) if sejalur else set(depan["nodes"])
    nb = set().union(*(s["nodes"] for s in seberang))
    ids_jalur = {id(s) for s in sejalur + seberang}
    uturn = [s["jarak"] for s in ruas if id(s) not in ids_jalur and s["panjang"] <= 60
             and s["nodes"] & na and s["nodes"] & nb and s["jarak"] <= JARAK_UTURN]
    return True, (min(uturn) if uturn else None)


def _estimasi(s, kepadatan, n300, dua_jalur):
    """Traffic motor (5 menit) & speed motor (km/jam) dari ciri jalan + keramaian sekitar."""
    fu = _batas(0.9 + 0.38 * math.log10(max(kepadatan, 50) / 1000.0), 0.65, 1.45)   # kepadatan penduduk kecamatan
    fl = _batas(0.85 + 0.30 * math.log10(max(n300, 5) / 40.0), 0.75, 1.30)          # kerapatan jalan 300 m
    lajur = FAKTOR_LAJUR.get(s["lajur"], 1.0)
    trafik = TRAFFIC_DASAR.get(s["fc"], 55) * lajur * fu * fl * (1.15 if dua_jalur else 1.0)
    dasar = SPEED_DASAR.get(s["sc"], 30)
    if s["lim"]:
        dasar = min(dasar, s["lim"] + 10)
    if lajur > 1 or dua_jalur:
        dasar += 5
    ramai = fu * fl
    speed = dasar * _batas(1.12 - 0.30 * (ramai - 0.8), 0.70, 1.15)
    return max(20, _bulat5(trafik)), max(10, _bulat5(speed)), ramai


def _pusat_kota(lat, lon, w):
    kab = (w.get("nama_kab") or "").upper()
    nm = re.sub(r"^(KAB\.|KABUPATEN|KOTA)\s*", "", kab).strip().title()
    cari = [f"Alun-Alun {nm}"] + ([f"Balai Kota {nm}"] if kab.startswith("KOTA") else [f"Kantor Bupati {nm}"])
    for t in cari:
        r = esri._cari(lat, lon, 80000, text=t)
        r = [x for x in r if nm.lower().split()[0] in x["name"].lower()] if nm else r
        if r:
            return r[0]
    return None


def kriteria_jalan(lat, lon, w, kepadatan, log=print):
    try:
        ruas = _here(lat, lon, 160)
    except Exception:
        ruas = []
    depan = _depan(ruas)
    if depan is None:
        log("  Data jalan HERE tidak ada di sekitar titik, memakai OpenStreetMap...")
        try:
            ruas = _osm(lat, lon, 160)
        except Exception:
            ruas = []
        depan = _depan(ruas)

    nama = density.rapikan(depan["name"]) if depan and depan["name"] else ""
    if not nama:
        nm, _ = esri.nama_jalan(lat, lon)
        nama = density.rapikan(nm) if nm else ""
    if depan is None:
        return {"nama": nama, "kelas": "Jalan Alternatif", "traffic": 50, "speed": 25, "jalur": "Hilir Mudik",
                "separator": "Tidak ada", "sumber": "tidak ada data jalan, nilai perkiraan minimum",
                "alasan": "Tidak ada ruas jalan dalam 80 m dari titik."}

    n300 = _here_jumlah(lat, lon, 300)
    if not n300:
        n300 = sum(1 for s in ruas if s["jarak"] <= 160) * 3
    dua_jalur, uturn = _separator(depan, ruas)
    if depan["kembar"] and not dua_jalur:
        dua_jalur = True
    trafik, speed, _ = _estimasi(depan, kepadatan, n300, dua_jalur)

    if dua_jalur:
        separator = "Ada + U-Turn" if uturn is not None else "Tidak ada U-Turn"
    else:
        separator = "Tidak ada"

    catatan = []
    if not dua_jalur and depan["arah"] == "B":
        jalur = "Hilir Mudik"
        catatan.append("jalan dua arah tanpa separator")
    elif dua_jalur and uturn is not None and trafik >= RAMAI:
        jalur = "Hilir Mudik"
        catatan.append(f"jalan ramai ber-separator, U-Turn {int(uturn)} m")
    else:
        pusat = _pusat_kota(lat, lon, w)
        if pusat:
            P = geo.LocalProj(lat, lon)
            px, py = P.xy(pusat["lat"], pusat["lon"])
            jalur = "Berangkat" if _dot(depan["vek"], (px, py)) >= 0 else "Pulang"
            catatan.append(f"arus di sisi toko {'menuju' if jalur == 'Berangkat' else 'menjauhi'} {pusat['name']}")
        else:
            jalur = "Berangkat"
            catatan.append("pusat kota tidak ditemukan, periksa manual")
        if dua_jalur:
            catatan.insert(0, f"jalan 2 jalur terpisah, U-Turn {int(uturn)} m" if uturn is not None
                           else f"jalan 2 jalur terpisah, tidak ada U-Turn dalam {JARAK_UTURN} m")
        else:
            catatan.insert(0, "jalan satu arah")
    lajur_txt = {1: "1 lajur", 2: "2-3 lajur", 3: "4+ lajur"}.get(depan["lajur"], "")
    return {
        "nama": nama, "kelas": KELAS.get(depan["fc"], "Jalan Alternatif"), "traffic": trafik, "speed": speed,
        "jalur": jalur, "separator": separator, "sumber": f"data jalan {depan['src']}",
        "alasan": f"{lajur_txt}/arah · " + " · ".join(catatan),
    }


# ------------------------------------------------------------------ perumahan
def _type_perumahan(lat, lon):
    """Pemukiman / Perumnas / Subsidi / Komersil dari perumahan terdekat (radius 500 m)."""
    hasil = esri._cari(lat, lon, 500, category="Residential Area")
    hasil = [h for h in hasil if re.search(r"(perum|griya|residen|cluster|regency|villa|graha|bumi|komplek|town)",
                                           h["name"], re.I)]
    if not hasil:
        return "Pemukiman", "Tidak ada perumahan dalam radius 500 m (permukiman kampung)"
    h = min(hasil, key=lambda h: h["dist"])
    nm = h["name"]
    if re.search(r"perumnas", nm, re.I):
        t = "Perumnas"
    elif KOMERSIL.search(nm):
        t = "Komersil"
    else:
        t = "Subsidi"
    lain = len(hasil) - 1
    return t, f"Perumahan terdekat: {nm} ({int(h['dist'])} m)" + (f", +{lain} perumahan lain" if lain else "")


def analisa(lat, lon, log=print):
    out = {"lat": lat, "lon": lon}
    log("Mendeteksi wilayah (Dukcapil)...")
    w = penduduk.wilayah_dari_titik(lat, lon)
    if not w:
        raise LookupError("Wilayah tidak ditemukan untuk koordinat ini (di luar Indonesia?)")
    out["wilayah"] = w
    log("Mengambil jumlah penduduk kecamatan terbaru...")
    out["penduduk"] = p = penduduk.kecamatan(w["no_prop"], w["no_kab"], w["no_kec"])
    try:
        kepadatan = p["jumlah_penduduk"] / float(p.get("luas_km2") or 0)
    except (ZeroDivisionError, TypeError, ValueError):
        kepadatan = 1000.0

    log("Membaca data jalan depan toko...")
    out["jalan"] = kriteria_jalan(lat, lon, w, kepadatan, log=log)

    log("Mencari type perumahan sekitar...")
    out["type_perumahan"], out["alasan_type"] = _type_perumahan(lat, lon)

    kel = w["nama_kel"].title()
    kec = w["nama_kec"].title()
    kab = w["nama_kab"].replace("KAB.", "Kabupaten").replace("KOTA", "Kota").title()
    out["alamat"] = ", ".join(x for x in (out["jalan"]["nama"], kel, f"Kec. {kec}", kab, w["nama_prop"].title()) if x)
    return out
