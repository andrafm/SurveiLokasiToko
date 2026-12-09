"""Jumlah penduduk resmi dari GIS Dukcapil Kemendagri (gis.dukcapil.kemendagri.go.id).

Setiap kali dipakai, aplikasi membaca daftar layanan di server dan memilih
periode data yang paling baru (AGR_VISUAL_KEC_xxxxxx / _FIX), jadi kalau
Dukcapil menerbitkan data semester baru, aplikasi otomatis memakainya.
"""
import datetime
import re
import time

from . import net

ROOT = "https://gis.dukcapil.kemendagri.go.id/arcgis/rest/services"
# Layer "_FIX" tidak bertanggal; dari isinya ia lebih baru dari 202401, jadi dianggap ±202412.
FIX_RANK = 202412


_LAYER_MEM = {}


def _layers(level):
    """Daftar (rank, nama_layanan, url_layer) untuk level KEC / KEL, terbaru dulu.

    Disimpan di memori 6 jam & di disk; kalau server daftar layanan sedang lambat, pakai daftar terakhir.
    """
    mem = _LAYER_MEM.get(level)
    if mem and time.time() - mem[0] < 6 * 3600:
        return mem[1]
    key = f"dukcapil_layer_{level}.json"
    try:
        out = _layers_server(level)
    except Exception:
        out = None
    if out:
        net.cache_write(key, out)
    else:
        out = [tuple(x) for x in (net.cache_read(key) or [])]
        if not out:
            raise ConnectionError("Server Dukcapil tidak bisa diakses. Coba lagi beberapa saat.")
    _LAYER_MEM[level] = (time.time(), out)
    return out


def _layers_server(level):
    svc = net.get_json(ROOT, {"f": "json"}, timeout=30)
    found = {}
    for s in svc.get("services", []):
        m = re.fullmatch(r"(?:giskemendagri_sde_)?AGR_VISUAL_" + level + r"_(FIX|\d{6})", s["name"])
        if not m or s["type"] != "MapServer":
            continue
        rank = FIX_RANK if m.group(1) == "FIX" else int(m.group(1))
        found[s["name"]] = rank
    out = []
    for name, rank in sorted(found.items(), key=lambda kv: -kv[1]):
        try:
            info = net.get_json(f"{ROOT}/{name}/MapServer", {"f": "json"}, timeout=30)
            lid = info["layers"][0]["id"]
            out.append((rank, name, f"{ROOT}/{name}/MapServer/{lid}"))
        except Exception:
            continue
    return out


def _periode(rank):
    if rank == FIX_RANK:
        return "Data terbaru Dukcapil"
    return f"Periode {str(rank)[:4]}-{str(rank)[4:]}"


def kecamatan(no_prop, no_kab, no_kec):
    """Kembalikan dict penduduk kecamatan. Jika server mati, pakai cache terakhir."""
    key = f"penduduk_kec_{no_prop}.{no_kab}.{no_kec}.json"
    try:
        gagal = None
        for rank, name, url in _layers("KEC"):
            try:
                d = net.get_json(url + "/query", {
                    "where": f"no_prop={no_prop} AND no_kab={no_kab} AND no_kec={no_kec}",
                    "outFields": "*", "returnGeometry": "false", "f": "json"}, timeout=40)
            except Exception as e:   # satu layer gagal -> coba layer berikutnya
                gagal = e
                continue
            feats = d.get("features") or []
            a = {k.lower(): v for k, v in feats[0]["attributes"].items()} if feats else {}
            if a.get("jumlah_penduduk"):
                res = {
                    "kecamatan": a.get("nama_kec"), "kabupaten": a.get("nama_kab"),
                    "jumlah_penduduk": int(a["jumlah_penduduk"]),
                    "jumlah_kk": a.get("jumlah_kk"),
                    "luas_km2": a.get("luas_wilayah"),
                    "kepadatan": a.get("kepadatan_penduduk"),
                    "sumber": f"Dukcapil Kemendagri - {_periode(rank)} ({name})",
                    "diambil": datetime.date.today().isoformat(),
                }
                net.cache_write(key, res)
                return res
        if gagal:
            raise gagal
        raise LookupError("Kecamatan tidak ada di data Dukcapil")
    except Exception as e:
        old = net.cache_read(key)
        if old:
            old["sumber"] += f" [cache {old.get('diambil')}, server gagal: {e}]"
            return old
        raise


def wilayah_dari_titik(lat, lon):
    """Deteksi prov/kab/kec/kel dari koordinat (poligon desa Dukcapil)."""
    for rank, name, url in _layers("KEL"):
        try:
            d = net.get_json(url + "/query", {
                "geometry": f"{lon},{lat}", "geometryType": "esriGeometryPoint", "inSR": "4326",
                "spatialRel": "esriSpatialRelIntersects",
                "outFields": "no_prop,no_kab,no_kec,no_kel,nama_prop,nama_kab,nama_kec,nama_kel,jumlah_penduduk",
                "returnGeometry": "false", "f": "json"}, timeout=40)
        except Exception:
            continue
        feats = d.get("features") or []
        if feats:
            # layer lama memakai nama kolom huruf besar (NO_PROP), layer baru huruf kecil
            a = {k.lower(): v for k, v in feats[0]["attributes"].items()}
            if a.get("no_prop") is None:
                continue
            a["kode_kec"] = f"{a['no_prop']:02d}.{a['no_kab']:02d}.{a['no_kec']:02d}"
            a["kode_kel"] = f"{a['kode_kec']}.{a['no_kel']}"
            return a
    return None
