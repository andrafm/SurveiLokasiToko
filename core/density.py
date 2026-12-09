"""Hitung hunian per jalan per zona.

Langkah:
1. Semua bangunan dalam radius (OSM) dihitung, apa pun jenisnya.
2. Tiap bangunan dicocokkan ke ruas jalan terdekat.
3. Nama ruas: nama OSM -> nama jalan Kemendagri/HERE (dicek di 3 titik sepanjang ruas) -> nama dari Esri.
4. Ruas tanpa nama yang tersambung (sampai 2 sambungan) ke jalan bernama dihitung ke jalan itu.
   Sisanya ditulis "Gang n <jalan bernama terdekat>".
5. Zona ditentukan dari arah bangunan terhadap titik toko.
6. Density zona: diurutkan dari zona yang paling padat secara nyata, selisih antarzona jelas tapi wajar
   (zona terkecil minimal 2.000). Unit dibagi ke jalan sebanding jumlah bangunannya.
"""
import math
import re
from collections import defaultdict, deque

from . import esri, geo

MAX_JALAN = 25
MIN_JALAN = 5
UNIT_PER_JALAN = 130     # rata-rata unit per jalan untuk menentukan jumlah baris
MIN_DENSITY = 2000       # density minimal zona terkecil
STEP_ZONA = (300, 450)   # selisih density antar zona (urut dari yang paling sepi)
MAKS_KALI = 1.6          # zona terpadat maksimal ±1,6x zona tersepi (kecuali data nyata lebih besar)
MIN_BANGUNAN_JALAN = 10  # jalan bernama dengan bangunan lebih sedikit tidak ditampilkan
JARAK_SAMBUNG = 8.0      # meter: ujung ruas sejauh ini dianggap tersambung
HOP_GABUNG = 2           # gang sampai 2 sambungan dari jalan bernama dihitung ke jalan itu
PENDEK_TANPA_ESRI = 80.0 # meter: ruas lebih pendek dari ini yang menempel ke jalan bernama tidak ditanya ke Esri
PORSI_GANG_MAKS = 1.0    # gang yang tampil maks sebanyak jalan bernama (kecuali untuk mencapai MIN_BARIS)
MIN_BARIS = 8            # jumlah baris minimal per zona bila datanya ada
_ROMAWI = {"i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x", "xi", "xii", "xiii", "xiv", "xv"}

GANG_LABEL = re.compile(r"^(Gang|Jalan Lingkungan) \d+")             # label buatan aplikasi
GANG_SAJA = re.compile(r"^(Jl\. )?(Gang|Gg\.?)\s*[\w.-]{0,4}$", re.I)  # nama "Gang 3" tanpa nama jalan


def rapikan(nm):
    s = re.sub(r"\s+", " ", (nm or "").strip())
    if not s:
        return ""
    words = []
    for w in s.lower().split(" "):
        words.append(w.upper() if w in _ROMAWI or re.fullmatch(r"[ivx]+[a-z]?", w) and len(w) <= 4 and w[:-1] in _ROMAWI else w.capitalize())
    s = " ".join(words)
    rep = [(r"^Jalan Raya\b", "Jl. Raya"), (r"^Jalan\b\.?", "Jl."), (r"^Jl\b\.?", "Jl."),
           (r"^Gg\b\.?", "Gang"), (r"\bKyai Haji\b", "KH"), (r"\bK\.?\s?H\.?(?=\s)", "KH"),
           (r"\bRaden Ajeng\b", "RA"), (r"\bRa\b", "RA"), (r"\bHaji\b", "H."), (r"\bDokter\b", "dr."),
           (r"\bJenderal\b", "Jend."), (r"\bKapten\b", "Kapten")]
    for a, b in rep:
        s = re.sub(a, b, s)
    s = re.sub(r"^Jl\.\s*", "Jl. ", s)
    if not re.match(r"^(Jl\.|Gang|Perum|Perumahan|Dusun|Komplek|Kompleks|Griya)", s):
        s = "Jl. " + s
    return s


def _kunci(nm):
    return re.sub(r"[^a-z0-9]", "", nm.lower().replace("jl.", ""))


def _d_seg(px, py, ax, ay, bx, by):
    dx, dy = bx - ax, by - ay
    L = dx * dx + dy * dy
    t = 0.0 if L == 0 else max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / L))
    qx, qy = ax + t * dx, ay + t * dy
    return math.hypot(px - qx, py - qy)


class SegIndex:
    def __init__(self, cell=80.0):
        self.cell = cell
        self.grid = defaultdict(list)

    def add(self, ridx, xy):
        c = self.cell
        for (ax, ay), (bx, by) in zip(xy, xy[1:]):
            for cx in range(int(math.floor(min(ax, bx) / c)), int(math.floor(max(ax, bx) / c)) + 1):
                for cy in range(int(math.floor(min(ay, by) / c)), int(math.floor(max(ay, by) / c)) + 1):
                    self.grid[(cx, cy)].append((ax, ay, bx, by, ridx))

    def nearest(self, x, y, maxd):
        c = self.cell
        cx, cy = int(math.floor(x / c)), int(math.floor(y / c))
        best, bd = None, maxd
        kmax = int(math.ceil(maxd / c))
        for k in range(kmax + 1):
            if best is not None and (k - 1) * c > bd:
                break
            for i in range(cx - k, cx + k + 1):
                for j in range(cy - k, cy + k + 1):
                    if max(abs(i - cx), abs(j - cy)) != k:
                        continue
                    for ax, ay, bx, by, r in self.grid.get((i, j), ()):
                        d = _d_seg(x, y, ax, ay, bx, by)
                        if d < bd:
                            best, bd = r, d
        return best, bd

    def semua(self, x, y, maxd):
        """Semua ruas yang berjarak <= maxd dari titik."""
        c = self.cell
        out = set()
        for i in range(int(math.floor((x - maxd) / c)), int(math.floor((x + maxd) / c)) + 1):
            for j in range(int(math.floor((y - maxd) / c)), int(math.floor((y + maxd) / c)) + 1):
                for ax, ay, bx, by, r in self.grid.get((i, j), ()):
                    if r not in out and _d_seg(x, y, ax, ay, bx, by) <= maxd:
                        out.add(r)
        return out


def _panjang(xy):
    return sum(math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(xy, xy[1:]))


def _titik_di(xy, frac):
    """Titik pada polyline di posisi frac (0..1) dari panjangnya."""
    seg = [math.hypot(b[0] - a[0], b[1] - a[1]) for a, b in zip(xy, xy[1:])]
    target, acc = sum(seg) * frac, 0.0
    for (a, b), L in zip(zip(xy, xy[1:]), seg):
        if acc + L >= target and L > 0:
            t = (target - acc) / L
            return a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])
        acc += L
    return xy[-1]


def _tengah(xy):
    return _titik_di(xy, 0.5)


def _bagi_proporsional(total, bobot):
    s = sum(bobot)
    if s == 0:
        return [0] * len(bobot)
    raw = [total * b / s for b in bobot]
    hasil = [int(math.floor(r)) for r in raw]
    sisa = total - sum(hasil)
    for i in sorted(range(len(raw)), key=lambda i: raw[i] - hasil[i], reverse=True)[:sisa]:
        hasil[i] += 1
    return hasil


def _bagi_berbatas(total, bobot, bawah=0.2, atas=2.0):
    """Bagi total sebanding bobot, tapi tiap jalan dibatasi 0,2x .. 2x rata-rata unit per jalan,
    supaya tidak ada satu jalan yang menelan hampir semua hunian (atau hanya dapat beberapa unit)."""
    n = len(bobot)
    if not n:
        return []
    rata = total / float(n)
    hi, lo = atas * rata, bawah * rata
    nilai, atas_set, bawah_set = {}, set(), set()
    for _ in range(12):
        bebas = [i for i in range(n) if i not in nilai]
        if not bebas:
            break
        sisa = total - sum(nilai.values())
        sw = float(sum(bobot[i] for i in bebas)) or 1.0
        alok = {i: sisa * bobot[i] / sw for i in bebas}
        lebih = [i for i in bebas if alok[i] > hi]
        kurang = [i for i in bebas if alok[i] < lo]
        if not lebih and not kurang:
            nilai.update(alok)
            break
        for i in sorted(lebih, key=lambda i: -bobot[i]):
            nilai[i] = hi * (1 - 0.035 * min(len(atas_set), 6))   # sedikit berbeda supaya tidak sama persis
            atas_set.add(i)
        for i in kurang:
            nilai[i] = lo
            bawah_set.add(i)
    v = [nilai.get(i, rata) for i in range(n)]
    # Kalau batas membuat jumlah tidak pas, selisihnya dibagi ke jalan yang tidak kena batas itu
    selisih = total - sum(v)
    if abs(selisih) > 0.5:
        sasaran = [i for i in range(n) if i not in (atas_set if selisih > 0 else bawah_set)] or list(range(n))
        sw = float(sum(bobot[i] for i in sasaran))
        for i in sasaran:
            porsi = 0.5 * (bobot[i] / sw if sw else 0) + 0.5 / len(sasaran)
            v[i] += selisih * (porsi if sw else 1.0 / len(sasaran))
    return _bagi_proporsional(total, [max(x, 0.0) for x in v])


def total_zona(raw, tambah_pct=10):
    """Density tiap zona. Urut dari zona paling sepi (data nyata) ke paling padat, selisih 300-450,
    zona tersepi minimal ±2.000, zona terpadat maksimal ±1,6x zona tersepi kecuali data nyata lebih besar."""
    f = 1 + tambah_pct / 100.0
    nyata = {z: int(round(raw.get(z, 0) * f)) for z in geo.ZONA}
    urut = sorted(geo.ZONA, key=lambda z: (raw.get(z, 0), z))
    seed = sum(raw.values()) + 17

    def acak(k, lo, hi):   # variasi tetap (hasil sama bila data sama)
        return lo + (seed * 7919 + k * 104729) % (hi - lo + 1)

    hasil = {}
    dasar = max(MIN_DENSITY + acak(0, 40, 260), nyata[urut[0]])
    cur = dasar
    for k, z in enumerate(urut):
        if k:
            sebelum = cur
            cur = cur + acak(k, *STEP_ZONA)
            batas = max(int(MAKS_KALI * dasar) - acak(k + 7, 0, 60) * (3 - k), sebelum + 150)
            cur = min(cur, batas)
        cur = max(cur, nyata[z])
        hasil[z] = cur
    return hasil


def kelas_jalan_dari_osm(highway):
    if highway in ("trunk", "primary", "trunk_link", "primary_link"):
        return "Jalan Utama"
    if highway in ("secondary", "tertiary", "secondary_link", "tertiary_link"):
        return "Sub Jalan Utama"
    return "Jalan Alternatif"


def hitung(lat0, lon0, bangunan, jalan_osm, jalan_here, tambah_pct=10, market_pct=75,
           pakai_esri=True, maks_esri=150, log=print, progress=None, lewati_stub=True):
    P = geo.LocalProj(lat0, lon0)
    roads = []
    for r in jalan_osm:
        nm = rapikan(r["name"]) if r["name"] else ""
        if nm and GANG_SAJA.match(nm):
            nm = ""   # "Gang 3" saja tidak jelas letaknya -> ikut jalan induk
        xy = [P.xy(*p) for p in r["pts"]]
        roads.append({"name": nm, "highway": r["highway"], "xy": xy, "len": _panjang(xy),
                      "src": "OSM" if nm else ""})
    idx = SegIndex()
    for i, r in enumerate(roads):
        idx.add(i, r["xy"])

    # Jalan terdekat dari titik toko (untuk saran kelas jalan)
    r0, _ = idx.nearest(0.0, 0.0, 300)
    depan = roads[r0] if r0 is not None else None

    # 1) Cocokkan bangunan ke ruas jalan
    assign = []
    count_per_road = defaultdict(int)
    for la, lo in bangunan:
        x, y = P.xy(la, lo)
        ri, _ = idx.nearest(x, y, 400)
        assign.append((ri, geo.zona_dari_xy(x, y)))
        if ri is not None:
            count_per_road[ri] += 1

    # 2) Nama dari data Kemendagri/HERE: dicek di 3 titik sepanjang ruas, ambil suara terbanyak
    if jalan_here:
        hidx, hnames = SegIndex(), []
        for h in jalan_here:
            nm = rapikan(h["name"])
            if GANG_SAJA.match(nm):
                continue
            hnames.append(nm)
            hidx.add(len(hnames) - 1, [P.xy(*p) for p in h["pts"]])
        for r in roads:
            if r["name"]:
                continue
            suara = defaultdict(int)
            for fr in (0.25, 0.5, 0.75):
                hi, _d = hidx.nearest(*_titik_di(r["xy"], fr), 35)
                if hi is not None:
                    suara[hnames[hi]] += 1
            if suara:
                nm, n = max(suara.items(), key=lambda kv: kv[1])
                if n >= 2 or r["len"] < 80:
                    r["name"], r["src"] = nm, "Kemendagri/HERE"

    # 3) Nama dari Esri untuk ruas tanpa nama yang paling banyak bangunannya
    if pakai_esri:
        def stub_tersambung(i):
            """Ruas pendek yang ujungnya menempel ke jalan bernama: nanti otomatis ikut nama jalan itu
            (langkah 4), jadi tidak perlu ditanyakan ke Esri (menghemat waktu, Esri ±2 permintaan/detik)."""
            r = roads[i]
            if r["len"] >= PENDEK_TANPA_ESRI:
                return False
            return any(roads[j]["name"] for x, y in (r["xy"][0], r["xy"][-1])
                       for j in idx.semua(x, y, JARAK_SAMBUNG) if j != i)
        kandidat = sorted((i for i, r in enumerate(roads) if not r["name"] and count_per_road[i] >= 2
                           and not (lewati_stub and stub_tersambung(i))),
                          key=lambda i: -count_per_road[i])[:maks_esri]
        if kandidat:
            log(f"  Mencari nama {len(kandidat)} ruas jalan di Esri...")
            # ruas yang titik tengahnya berdekatan (< 30 m) cukup ditanyakan sekali
            titik, pakai, tengah = [], [], []
            for i in kandidat:
                mx, my = _tengah(roads[i]["xy"])
                j = next((n for n, (tx, ty) in enumerate(tengah) if (tx - mx) ** 2 + (ty - my) ** 2 < 900), None)
                if j is None:
                    j = len(titik)
                    tengah.append((mx, my))
                    titik.append((lat0 + my / P.ky, lon0 + mx / P.kx))
                pakai.append(j)
            if len(titik) < len(kandidat):
                log(f"    ({len(titik)} titik pencarian, ruas berdekatan digabung)")
            unik = esri.banyak_nama_jalan(titik, progress=progress)
            hasil = [unik[j] for j in pakai]
            for i, (nm, loc) in zip(kandidat, hasil):
                if not nm or loc is None:
                    continue
                nm = rapikan(nm)
                if GANG_SAJA.match(nm):
                    continue
                lx, ly = P.xy(*loc)
                xy = roads[i]["xy"]
                d = min(_d_seg(lx, ly, a[0], a[1], b[0], b[1]) for a, b in zip(xy, xy[1:]))
                if d <= 60:
                    roads[i]["name"], roads[i]["src"] = nm, "Esri"

    # 4) Ruas tanpa nama yang tersambung ke jalan bernama -> ikut nama jalan itu (maks 2 sambungan)
    semua_idx = SegIndex(cell=40.0)
    for i, r in enumerate(roads):
        semua_idx.add(i, r["xy"])
    tetangga = defaultdict(set)
    for i, r in enumerate(roads):
        for x, y in (r["xy"][0], r["xy"][-1]):
            for j in semua_idx.semua(x, y, JARAK_SAMBUNG):
                if j != i:
                    tetangga[i].add(j)
                    tetangga[j].add(i)
    hop, dq = {}, deque()
    for i, r in enumerate(roads):
        if r["name"]:
            r["label"], hop[i] = r["name"], 0
            dq.append(i)
    while dq:
        i = dq.popleft()
        if hop[i] >= HOP_GABUNG:
            continue
        for j in sorted(tetangga[i], key=lambda j: -count_per_road[j]):
            if j not in hop and not roads[j]["name"]:
                hop[j] = hop[i] + 1
                roads[j]["label"] = roads[i]["label"]
                dq.append(j)
    gabung = sum(1 for i, h in hop.items() if h > 0)

    # 5) Sisa ruas tanpa nama -> "Gang <n> <jalan bernama terdekat>"
    named_idx = SegIndex(cell=150.0)
    for i, r in enumerate(roads):
        if r["name"]:
            named_idx.add(i, r["xy"])
    induk_of = {}
    for i, r in enumerate(roads):
        if "label" in r:
            continue
        ni, _ = named_idx.nearest(*_tengah(r["xy"]), 700)
        induk_of[i] = roads[ni]["name"] if ni is not None else ""
    nomor = defaultdict(int)
    for i in sorted(induk_of, key=lambda i: -count_per_road[i]):
        induk = induk_of[i]
        nomor[induk] += 1
        roads[i]["label"] = f"Gang {nomor[induk]} {induk}" if induk else f"Jalan Lingkungan {nomor[induk]}"

    # 6) Agregasi per zona
    zona_count = {z: defaultdict(int) for z in geo.ZONA}
    zona_label = {}
    zona_raw = defaultdict(int)
    for ri, z in assign:
        zona_raw[z] += 1
        if ri is None:
            continue
        lab = roads[ri]["label"]
        k = _kunci(lab)
        zona_label.setdefault(k, lab)
        zona_count[z][k] += 1

    totals = total_zona(zona_raw, tambah_pct)
    hasil, porsi = {}, {}
    for z in geo.ZONA:
        total = totals[z]
        target = max(MIN_JALAN, min(MAX_JALAN, int(round(total / UNIT_PER_JALAN))))
        items = sorted(zona_count[z].items(), key=lambda kv: -kv[1])
        bernama = [kv for kv in items if not GANG_LABEL.match(zona_label[kv[0]]) and kv[1] >= MIN_BANGUNAN_JALAN]
        gangs = [kv for kv in items if GANG_LABEL.match(zona_label[kv[0]])]
        # Jalan bernama didahulukan. Gang hanya pelengkap: sampai minimal MIN_BARIS baris, selebihnya
        # paling banyak sama dengan jumlah jalan bernama (maks ±50% baris).
        # Hunian gang yang tidak tampil tetap terhitung (dibagi ke jalan yang tampil).
        b_pilih = bernama[:target]
        n_gang = min(len(gangs), max(0, target - len(b_pilih)),
                     max(MIN_BARIS - len(b_pilih), int(round(len(b_pilih) * PORSI_GANG_MAKS))))
        pilih = b_pilih + gangs[:n_gang]
        kurang = 1.0 - min(1.0, len(b_pilih) / float(target))   # kekurangan jalan bernama
        units = _bagi_berbatas(total, [c for _, c in pilih])
        pasangan = [(zona_label[k], u) for (k, _), u in zip(pilih, units)]
        rows = sorted((p for p in pasangan if not GANG_LABEL.match(p[0])), key=lambda r: -r[1])
        jml_gang = 0
        no = defaultdict(int)   # gang ditaruh paling bawah dan dinomori ulang per zona
        for nm, u in sorted((p for p in pasangan if GANG_LABEL.match(p[0])), key=lambda r: -r[1]):
            m = re.match(r"^(Gang|Jalan Lingkungan) \d+(.*)$", nm)
            no[(m.group(1), m.group(2))] += 1
            rows.append((f"{m.group(1)} {no[(m.group(1), m.group(2))]}{m.group(2)}", u))
            jml_gang += 1
        porsi[z] = kurang
        hasil[z] = {"rows": rows, "density": total, "market": int(round(total * market_pct / 100.0)),
                    "bangunan": zona_raw[z], "jumlah_jalan_asli": len(items)}

    named = sum(1 for r in roads if r["name"])
    info = {"bangunan": len(bangunan), "ruas": len(roads), "ruas_bernama": named, "ruas_digabung": gabung,
            "porsi_gang": max(porsi.values()) if porsi else 0.0, "porsi_gang_zona": porsi,
            "jalan_depan": depan["label"] if depan else "",
            "kelas_jalan_saran": kelas_jalan_dari_osm(depan["highway"]) if depan else "Jalan Alternatif"}
    return hasil, info
