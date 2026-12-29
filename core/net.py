"""HTTP kecil berbasis urllib (tanpa library tambahan) + folder cache portable."""
import gzip
import http.client
import json
import os
import ssl
import socket
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

# ---------------------------------------------------------------------------
# Koneksi cepat: beberapa server (mis. Dukcapil) punya 2 alamat IP dan salah satunya
# mati. Bawaan Windows menunggu ±21 detik sebelum mencoba alamat berikutnya.
# Di sini tiap alamat diberi batas 4 detik, dan alamat yang gagal diingat.
_CONNECT_TIMEOUT = 4.0
_ip_buruk = set()
_ip_lock = threading.Lock()
_asli_create_connection = socket.create_connection


def _create_connection(address, timeout=socket._GLOBAL_DEFAULT_TIMEOUT, source_address=None, **kw):
    host, port = address[0], address[1]
    try:
        infos = socket.getaddrinfo(host, port, 0, socket.SOCK_STREAM)
    except OSError:
        return _asli_create_connection(address, timeout, source_address, **kw)
    infos.sort(key=lambda i: i[4][0] in _ip_buruk)  # alamat yang pernah gagal dicoba terakhir
    err = None
    for fam, typ, proto, _, sa in infos:
        s = socket.socket(fam, typ, proto)
        try:
            ct = _CONNECT_TIMEOUT
            if timeout is not socket._GLOBAL_DEFAULT_TIMEOUT and timeout is not None:
                ct = min(ct, timeout)
            s.settimeout(ct)
            if source_address:
                s.bind(source_address)
            s.connect(sa)
            s.settimeout(None if timeout is socket._GLOBAL_DEFAULT_TIMEOUT else timeout)
            with _ip_lock:
                _ip_buruk.discard(sa[0])
            return s
        except OSError as e:
            err = e
            s.close()
            with _ip_lock:
                _ip_buruk.add(sa[0])
    raise err or OSError(f"Tidak bisa terhubung ke {host}")


socket.create_connection = _create_connection

UA = "SurveiLokasi/1.0 (aplikasi desktop survei lokasi toko)"


def _dikompilasi():
    return getattr(sys, "frozen", False) or "__compiled__" in globals()


def base_dir():
    """Folder aplikasi: di samping .exe kalau sudah dibuild (Nuitka/PyInstaller), kalau tidak folder proyek."""
    if _dikompilasi():
        return os.path.dirname(os.path.abspath(sys.argv[0]))
    return os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def aset_dir():
    """Folder assets (ikon). Di exe satu-file, assets ikut dibongkar ke folder sementara di samping kode."""
    return os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "assets")


_folder = {}


def data_dir():
    """%LOCALAPPDATA%\\SurveiLokasiToko: tempat cache dan pengaturan."""
    return os.path.join(os.environ.get("LOCALAPPDATA") or os.path.expanduser("~"), "SurveiLokasiToko")


def folder_tulis(nama, utamakan_data=False):
    """Folder yang bisa ditulisi. Bawaan: di samping aplikasi, cadangan %LOCALAPPDATA%\\SurveiLokasiToko.
    utamakan_data=True membalik urutannya (dipakai untuk cache)."""
    if nama in _folder:
        return _folder[nama]
    calon = (base_dir(), data_dir())
    if utamakan_data:
        calon = calon[::-1]
    for induk in calon:
        d = os.path.join(induk, nama)
        try:
            os.makedirs(d, exist_ok=True)
            uji = os.path.join(d, ".tulis")
            with open(uji, "w") as f:
                f.write("1")
            os.remove(uji)
            _folder[nama] = d
            return d
        except OSError:
            continue
    raise OSError(f"Tidak ada folder yang bisa ditulisi untuk {nama}")


def cache_dir():
    return folder_tulis("cache", utamakan_data=True)


def _file_pengaturan():
    return os.path.join(os.path.dirname(cache_dir()), "pengaturan.json")


def baca_pengaturan(kunci, bawaan=None):
    try:
        with open(_file_pengaturan(), "r", encoding="utf-8") as f:
            return json.load(f).get(kunci, bawaan)
    except (OSError, ValueError, AttributeError):
        return bawaan


def simpan_pengaturan(kunci, nilai):
    p = _file_pengaturan()
    try:
        with open(p, "r", encoding="utf-8") as f:
            data = json.load(f)
        if not isinstance(data, dict):
            data = {}
    except (OSError, ValueError):
        data = {}
    data[kunci] = nilai
    try:
        with open(p + ".tmp", "w", encoding="utf-8") as f:
            json.dump(data, f, ensure_ascii=False)
        os.replace(p + ".tmp", p)
    except OSError:
        pass


def cache_read(name, max_age_days=None):
    p = os.path.join(cache_dir(), name)
    if not os.path.exists(p):
        return None
    if max_age_days is not None and time.time() - os.path.getmtime(p) > max_age_days * 86400:
        return None
    try:
        with open(p, "r", encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def cache_write(name, data):
    p = os.path.join(cache_dir(), name)
    tmp = p + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False)
    os.replace(tmp, p)


# ---------------------------------------------------------------------------
# Sambungan dipakai ulang (keep-alive). Sebelumnya tiap permintaan membuka sambungan HTTPS baru
# dan memuat ulang daftar sertifikat Windows (±50 ms CPU + jabat tangan TLS setiap kali).
_ctx = None
_ctx_lock = threading.Lock()
_idle = {}            # (scheme, host, port) -> [HTTPConnection siap pakai]
_idle_lock = threading.Lock()
MAKS_IDLE = 8         # sambungan menganggur per server
_ALIH = (301, 302, 303, 307, 308)


def _konteks():
    global _ctx
    with _ctx_lock:
        if _ctx is None:
            _ctx = ssl.create_default_context()
        return _ctx


def _ambil_sambungan(kunci, timeout):
    with _idle_lock:
        daftar = _idle.get(kunci)
        if daftar:
            c = daftar.pop()
            c.timeout = timeout
            if c.sock is not None:
                c.sock.settimeout(timeout)
            return c, True
    scheme, host, port = kunci
    if scheme == "https":
        return http.client.HTTPSConnection(host, port, timeout=timeout, context=_konteks()), False
    return http.client.HTTPConnection(host, port, timeout=timeout), False


def _kembalikan(kunci, c):
    with _idle_lock:
        daftar = _idle.setdefault(kunci, [])
        if len(daftar) < MAKS_IDLE:
            daftar.append(c)
            return
    c.close()


def _satu(method, url, body, headers, timeout):
    """Satu permintaan tanpa mengikuti pengalihan. Hasil: (status, header, isi)."""
    u = urllib.parse.urlsplit(url)
    if u.scheme not in ("http", "https"):
        raise urllib.error.URLError(f"skema tidak didukung: {u.scheme}")
    kunci = (u.scheme, u.hostname, u.port or (443 if u.scheme == "https" else 80))
    path = (u.path or "/") + (f"?{u.query}" if u.query else "")
    hdr = {"User-Agent": UA, "Accept-Encoding": "gzip", "Connection": "keep-alive", **(headers or {})}
    while True:
        c, dipakai_ulang = _ambil_sambungan(kunci, timeout)
        try:
            c.request(method, path, body=body, headers=hdr)
            r = c.getresponse()
            isi = r.read()
        except (http.client.RemoteDisconnected, http.client.BadStatusLine, ConnectionResetError,
                ConnectionAbortedError, BrokenPipeError) as e:
            c.close()
            if dipakai_ulang:      # sambungan lama sudah ditutup server: coba sekali dengan yang baru
                continue
            raise urllib.error.URLError(e)
        except socket.timeout:
            c.close()
            raise
        except (OSError, http.client.HTTPException) as e:
            c.close()
            raise urllib.error.URLError(e)
        if r.will_close:
            c.close()
        else:
            _kembalikan(kunci, c)
        if (r.getheader("Content-Encoding") or "").lower() == "gzip":
            isi = gzip.decompress(isi)
        return r.status, r.headers, isi


def _minta(method, url, body=None, headers=None, timeout=30):
    """Permintaan HTTP dengan pengalihan diikuti (seperti urllib). Hasil: (isi bytes, url akhir).
    Status >= 400 menjadi urllib.error.HTTPError, gangguan jaringan menjadi URLError."""
    for _ in range(10):
        status, hdr, isi = _satu(method, url, body, headers, timeout)
        if status in _ALIH and hdr.get("Location"):
            url = urllib.parse.urljoin(url, hdr["Location"])
            if status in (301, 302, 303) and method == "POST":
                method, body, headers = "GET", None, None
            continue
        if status >= 400:
            raise urllib.error.HTTPError(url, status, http.client.responses.get(status, ""), hdr, None)
        return isi, url
    raise urllib.error.URLError("terlalu banyak pengalihan")


def ambil_bytes(url, timeout=30):
    """GET mentah (gambar peta). Kesalahan jaringan/HTTP dilempar apa adanya."""
    return _minta("GET", url, timeout=timeout)[0]


def get(url, params=None, timeout=30, retries=2):
    if params:
        url = url + ("&" if "?" in url else "?") + urllib.parse.urlencode(params)
    last = None
    for i in range(retries + 1):
        try:
            isi, akhir = _minta("GET", url, timeout=timeout)
            return isi.decode("utf-8", "replace"), akhir
        except (urllib.error.URLError, TimeoutError, ConnectionError) as e:
            last = e
            time.sleep(1.5 * (i + 1))
    raise ConnectionError(f"Gagal mengakses {url.split('?')[0]}: {last}")


def get_json(url, params=None, timeout=30, retries=2):
    text, _ = get(url, params, timeout, retries)
    try:
        return json.loads(text)
    except ValueError:
        raise ConnectionError(f"Respon bukan JSON dari {url.split('?')[0]}")


def post_form(url, data, timeout=120):
    body = urllib.parse.urlencode(data).encode()
    isi, _ = _minta("POST", url, body, {"Content-Type": "application/x-www-form-urlencoded"}, timeout)
    return isi.decode("utf-8", "replace")
