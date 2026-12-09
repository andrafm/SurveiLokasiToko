"""Daftar wilayah bertingkat (Provinsi > Kab/Kota > Kecamatan > Kelurahan/Desa).

Sumber: wilayah.id (kode Kemendagri terbaru). Disimpan di cache supaya cepat
dan tetap bisa dipakai saat offline; diperbarui otomatis tiap 90 hari.
"""
from . import net

API = "https://wilayah.id/api"


def _load(kind, code=None):
    name = f"wilayah_{kind}{'_' + code if code else ''}.json"
    cached = net.cache_read(name, max_age_days=90)
    if cached:
        return cached
    url = f"{API}/{kind}.json" if not code else f"{API}/{kind}/{code}.json"
    try:
        data = net.get_json(url, timeout=20)["data"]
        rows = [(d["code"], d["name"]) for d in data]
        net.cache_write(name, rows)
        return rows
    except Exception:
        old = net.cache_read(name)  # cache lama lebih baik daripada kosong
        if old:
            return old
        raise


def provinsi():
    return _load("provinces")


def kabupaten(kode_prov):
    return _load("regencies", kode_prov)


def kecamatan(kode_kab):
    return _load("districts", kode_kab)


def kelurahan(kode_kec):
    return _load("villages", kode_kec)


def kode_dukcapil(kode):
    """'35.09.02' -> (35, 9, 2) sesuai kolom no_prop/no_kab/no_kec Dukcapil."""
    return tuple(int(p) for p in kode.split("."))
