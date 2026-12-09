"""Koordinat: baca dari teks / link Google Maps, jarak, arah, dan zona."""
import math
import re
import urllib.parse

from . import net

_NUM = r"(-?\d{1,3}\.\d+)"


def _valid(lat, lon):
    return -90 <= lat <= 90 and -180 <= lon <= 180


def _dms_to_dec(d, m, s, hemi):
    v = float(d) + float(m) / 60 + float(s) / 3600
    return -v if hemi.upper() in ("S", "W") else v


def parse_coords(text):
    """Cari koordinat di teks atau URL. Kembalikan (lat, lon) atau None."""
    t = urllib.parse.unquote(text or "")
    # Titik tempat yang dipilih (paling akurat) di URL Google Maps
    m = re.search(r"!3d" + _NUM + r"!4d" + _NUM, t)
    if m:
        return float(m.group(1)), float(m.group(2))
    for pat in (r"[?&](?:q|query|ll|destination|center)=" + _NUM + r",\s*" + _NUM,
                r"@" + _NUM + r",\s*" + _NUM,
                r"(?<![\d.])" + _NUM + r"\s*,\s*" + _NUM):
        m = re.search(pat, t)
        if m:
            lat, lon = float(m.group(1)), float(m.group(2))
            if _valid(lat, lon):
                return lat, lon
    m = re.search(r"(\d+)°\s*(\d+)'\s*([\d.]+)\"?\s*([NS])\s+(\d+)°\s*(\d+)'\s*([\d.]+)\"?\s*([EW])", t)
    if m:
        g = m.groups()
        return _dms_to_dec(*g[:4]), _dms_to_dec(*g[4:])
    return None


def resolve_input(text):
    """Teks bisa berupa 'lat, lon' atau link Google Maps (termasuk maps.app.goo.gl)."""
    text = (text or "").strip()
    c = parse_coords(text)
    if c:
        return c
    if text.startswith("http"):
        body, final = net.get(text, timeout=20, retries=1)
        for cand in (final, body[:200000]):
            c = parse_coords(cand)
            if c:
                return c
            m = re.search(r"continue=([^&\"]+)", cand)  # halaman persetujuan cookie
            if m:
                c = parse_coords(urllib.parse.unquote(m.group(1)))
                if c:
                    return c
    raise ValueError("Koordinat tidak ditemukan. Isi format '-8.2765, 113.3725' atau tempel link Google Maps.")


class LocalProj:
    """Proyeksi sederhana ke meter di sekitar titik pusat (akurat untuk radius beberapa km)."""

    def __init__(self, lat0, lon0):
        self.lat0, self.lon0 = lat0, lon0
        self.kx = 111320.0 * math.cos(math.radians(lat0))
        self.ky = 110540.0

    def xy(self, lat, lon):
        return (lon - self.lon0) * self.kx, (lat - self.lat0) * self.ky


def dist_m(lat1, lon1, lat2, lon2):
    r = 6371000.0
    p1, p2 = math.radians(lat1), math.radians(lat2)
    dp, dl = p2 - p1, math.radians(lon2 - lon1)
    a = math.sin(dp / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 2 * r * math.asin(math.sqrt(a))


ZONA = ("BARAT", "SELATAN", "UTARA", "TIMUR")  # urutan sesuai template


def zona_dari_xy(x, y):
    """Utara 315-45°, Timur 45-135°, Selatan 135-225°, Barat 225-315°."""
    brg = (math.degrees(math.atan2(x, y)) + 360) % 360
    if brg >= 315 or brg < 45:
        return "UTARA"
    if brg < 135:
        return "TIMUR"
    if brg < 225:
        return "SELATAN"
    return "BARAT"


def bbox(lat, lon, radius_m):
    dlat = radius_m / 110540.0
    dlon = radius_m / (111320.0 * math.cos(math.radians(lat)))
    return lon - dlon, lat - dlat, lon + dlon, lat + dlat
