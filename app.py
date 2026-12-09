"""Survei Lokasi Toko - aplikasi desktop (tanpa AI).

Input : link Google Maps / koordinat + radius.
Tombol "Ambil Koordinat dan Deteksi Wilayah" mengisi otomatis: alamat, wilayah,
Kriteria Jalan (estimasi dari data jalan HERE), Kriteria Penduduk (Dukcapil) dan type perumahan.
Tombol PROSES menghitung Density 4 zona dan Faktor/Market Pendukung.
"""
import base64
import datetime
import math
import os
import queue
import subprocess
import threading
import tkinter as tk
import traceback
import urllib.parse
import urllib.request
import webbrowser
from concurrent.futures import Future
from tkinter import filedialog, messagebox, ttk

from core import density, esri, faktor, geo, lokasi, net, osm, penduduk, salin, tema, wilayah

APP = "Survei Lokasi Toko"
VERSI = "1.1"
PEMBAGI_MARKET_SHARE = 39.44
TAMBAH_HUNIAN_PCT = 10            # disembunyikan dari tampilan
AKSES_PCT = {"MUDAH": 75, "SULIT": 50}
RADIUS = {"1 KM": 1000, "1,5 KM": 1500, "2 KM": 2000}
JALUR = ["Berangkat", "Pulang", "Hilir Mudik"]
SEPARATOR = ["Ada + U-Turn", "Tidak ada U-Turn", "Tidak ada"]
TYPE_PERUMAHAN = ["Komersil", "Perumnas", "Subsidi", "Pemukiman"]
KELAS_JALAN = ["Jalan Utama", "Sub Jalan Utama", "Jalan Alternatif"]
BATAS_GANG = 0.30                 # porsi gang per zona di atas ini -> radius pencarian dinaikkan
TAMBAH_RADIUS = 250               # meter per kenaikan
MAKS_TAMBAH_RADIUS = 2
PEMBUAT = "AndraFM"
TAHUN = 2026
UKURAN = (1480, 1000)             # ukuran awal = ukuran minimum jendela
TEKS_PROSES = "▶  Proses Density + Faktor Pendukung"
PETA_URL = "https://server.arcgisonline.com/ArcGIS/rest/services/Canvas/World_Dark_Gray_Base/MapServer/export"


def angka(s, default=0):
    try:
        return int(float(str(s).replace(".", "").replace(",", ".").split()[0]))
    except (ValueError, IndexError):
        return default


def fmt(n):
    return f"{int(n):,}".replace(",", ".")


class FilterCombo(ttk.Combobox):
    """Combobox yang bisa diketik untuk menyaring isi. items: list (kode, nama)."""

    def __init__(self, master, on_pick=None, **kw):
        super().__init__(master, **kw)
        self.items, self.on_pick, self._kode = [], on_pick, None
        self.bind("<KeyRelease>", self._ketik)
        self.bind("<<ComboboxSelected>>", self._pilih)
        self.bind("<Return>", self._pilih)
        self.bind("<FocusOut>", self._pilih)

    def isi(self, items):
        self.items = items or []
        self["values"] = [n for _, n in self.items]
        self.set("")
        self._kode = None

    def _ketik(self, e):
        if e.keysym in ("Up", "Down", "Return", "Tab", "Escape"):
            return
        t = self.get().lower()
        self["values"] = [n for _, n in self.items if t in n.lower()] or [n for _, n in self.items]

    def _pilih(self, _e=None):
        nm = self.get()
        kode = next((k for k, n in self.items if n == nm), None)
        if kode is None:
            cocok = [(k, n) for k, n in self.items if nm.lower() and nm.lower() in n.lower()]
            if len(cocok) == 1:
                kode, nm = cocok[0]
                self.set(nm)
        if kode != self._kode:
            self._kode = kode
            if self.on_pick:
                self.on_pick(kode)

    def pilih_kode(self, kode):
        for k, n in self.items:
            if k == kode:
                self.set(n)
                self._kode = k
                return True
        return False

    @property
    def kode(self):
        return self._kode


class App(tk.Tk):
    def __init__(self):
        super().__init__()
        self.withdraw()
        self.title(f"{APP} v{VERSI}")
        tema.pasang(self)
        self._pasang_ikon()
        self._ukuran_awal()

        self.q = queue.Queue()
        self.v_satuan = tk.BooleanVar(value=False)
        self.sibuk = False
        self._alasan_type = "-"
        self._tile = {}            # cache gambar peta di memori
        self._tile_minta = set()
        self._peta_after = None
        self._futs = {}            # hasil/unduhan yang sedang atau sudah dihitung (lihat _sekali)
        self._kunci_pra = threading.Lock()
        self._tampil = set()       # kunci proses yang log-nya sedang ditampilkan
        self._reset_state()

        self._header()
        self._statusbar()
        nb = ttk.Notebook(self, style="Polos.TNotebook")
        nb.pack(fill="both", expand=True, padx=14, pady=(10, 6))
        self.nb = nb
        self.bartab = tema.BarTab(self.hdr_tab, nb)
        self.bartab.pack(side="left", fill="y")
        self.tab1, self.tab2, self.tab3 = (ttk.Frame(nb) for _ in range(3))
        for tab, judul in ((self.tab1, "Titik Lokasi & Kriteria"), (self.tab2, "Density / Kepadatan Penduduk"),
                           (self.tab3, "Faktor / Market Pendukung")):
            nb.add(tab, text=judul)
            self.bartab.tambah(tab, judul)
        self._tab1()
        self._tab2()
        self._tab3()
        self.toggle_log()          # log tampil sejak awal, bisa ditutup
        self.nb.select(self.tab1)
        tema.bilah_gelap(self)
        self.deiconify()
        self.after(100, self._poll)
        self.bg(wilayah.provinsi, self.cb_prov.isi, "Memuat daftar provinsi")

    def _reset_state(self):
        self.lat = self.lon = None
        self.zona = None
        self.hasil_faktor = {k: [] for _, _, it in faktor.STRUKTUR for k, _ in it}
        self.sumber = []
        self.analisa = None

    # ================================================================ kerangka
    def _pasang_ikon(self):
        d = net.aset_dir()
        try:
            self.iconbitmap(default=os.path.join(d, "ikon.ico"))
        except tk.TclError:
            pass
        skala = self.winfo_fpixels("1i") / 96.0
        n = min((20, 24, 28, 32), key=lambda s: abs(s - 20 * skala))
        try:
            self._ikon_kecil = tk.PhotoImage(file=os.path.join(d, f"ikon_{n}.png"))
        except tk.TclError:
            self._ikon_kecil = None

    def _ukuran_awal(self):
        sw, sh = self.winfo_screenwidth(), self.winfo_screenheight()
        w, h = min(UKURAN[0], sw - 16), min(UKURAN[1], sh - 72)
        self.geometry(f"{w}x{h}+{max(0, (sw - w) // 2)}+{max(0, (sh - h - 40) // 2)}")
        self.minsize(w, h)   # tidak bisa lebih kecil dari ukuran awal (supaya hasil tetap terbaca)

    def _header(self):
        h = tk.Frame(self, bg=tema.BG)
        h.pack(fill="x", padx=14, pady=(8, 0))
        judul = []
        if self._ikon_kecil:
            judul.append(tk.Label(h, image=self._ikon_kecil, bg=tema.BG))
            judul[-1].pack(side="left", padx=(0, 8))
        judul.append(tk.Label(h, text="Survei Lokasi Toko", bg=tema.BG, fg=tema.FG, font=tema.huruf(12, True)))
        judul[-1].pack(side="left")
        tk.Label(h, text=f"v{VERSI}  ·  by", bg=tema.BG, fg=tema.REDUP, font=tema.huruf(8)).pack(
            side="left", padx=(6, 4), pady=(4, 0))
        judul.append(tk.Label(h, text=PEMBUAT, bg=tema.BG, fg=tema.campur(tema.TTD, tema.BG, 0.5),
                              font=tema.huruf_ttd(self, 9)))
        judul[-1].pack(side="left", padx=(0, 30))
        for w in judul:   # klik logo / nama aplikasi -> kotak "Tentang"
            w.configure(cursor="hand2")
            w.bind("<Button-1>", lambda _e: self.tentang())
        self.hdr_tab = tk.Frame(h, bg=tema.BG)
        self.hdr_tab.pack(side="left", fill="y")
        self.btn_refresh = tema.Tombol(h, "⟳  Lokasi Baru", self.refresh)
        self.btn_refresh.pack(side="right")
        tk.Frame(self, bg=tema.GARIS, height=1).pack(fill="x")

    def _statusbar(self):
        """Bar status di bawah: progres + pesan terakhir + tombol log."""
        s = tk.Frame(self, bg=tema.BG)
        s.pack(side="bottom", fill="x", padx=14, pady=(0, 6))
        self.pb = ttk.Progressbar(s, maximum=100, length=160, style="Tipis.Horizontal.TProgressbar")
        self.pb.pack(side="left")
        self.l_status = tk.Label(s, text="Siap.", bg=tema.BG, fg=tema.MUTED, font=tema.huruf(8))
        self.l_status.pack(side="left", padx=10)
        self.btn_log = tema.Tombol(s, "Tampilkan log", self.toggle_log, jenis="teks", ukuran=8, padx=8, pady=2)
        self.btn_log.pack(side="right")
        self.log_frame = tk.Frame(self, bg=tema.LOG_BG, highlightthickness=1, highlightbackground=tema.GARIS)
        # Tanda pembuat di kanan log: warna dicampur ke latar = terlihat seperti opacity 45%
        ttd = tk.Frame(self.log_frame, bg=tema.LOG_BG)
        ttd.pack(side="right", padx=(10, 22))
        tk.Label(ttd, text=PEMBUAT, bg=tema.LOG_BG, fg=tema.campur(tema.TTD, tema.LOG_BG, 0.45),
                 font=tema.huruf_ttd(self, 22)).pack(anchor="e")
        tk.Label(ttd, text=f"{APP}  ·  v{VERSI}  ·  © {TAHUN}", bg=tema.LOG_BG,
                 fg=tema.campur(tema.MUTED, tema.LOG_BG, 0.45), font=tema.huruf(8)).pack(anchor="e", pady=(0, 2))
        self.txt_log = tk.Text(self.log_frame, height=6, state="disabled", font=("Consolas", 9), bg=tema.LOG_BG,
                               fg=tema.MUTED, insertbackground=tema.FG, relief="flat", highlightthickness=0,
                               padx=8, pady=4)
        self.txt_log.pack(side="left", fill="both", expand=True)
        self.log_tampil = False

    def toggle_log(self):
        if self.log_tampil:
            self.log_frame.pack_forget()
            self.btn_log.configure(text="Tampilkan log")
        else:
            self.log_frame.pack(side="bottom", fill="x", padx=14, pady=(0, 4), before=self.nb)
            self.btn_log.configure(text="Sembunyikan log")
        self.log_tampil = not self.log_tampil

    def tentang(self):
        """Kotak 'Tentang': nama aplikasi, versi, pembuat & sumber data."""
        if getattr(self, "_win_tentang", None) and self._win_tentang.winfo_exists():
            self._win_tentang.lift()
            return
        w = tk.Toplevel(self, bg=tema.PANEL, highlightthickness=1, highlightbackground=tema.GARIS)
        self._win_tentang = w
        w.withdraw()
        w.title(f"Tentang {APP}")
        w.resizable(False, False)
        w.transient(self)
        isi = tk.Frame(w, bg=tema.PANEL)
        isi.pack(padx=28, pady=22)
        try:
            self._ikon_besar = tk.PhotoImage(file=os.path.join(net.aset_dir(), "ikon.png")).subsample(4)
            tk.Label(isi, image=self._ikon_besar, bg=tema.PANEL).pack()
        except tk.TclError:
            pass
        tk.Label(isi, text=APP, bg=tema.PANEL, fg=tema.FG, font=tema.huruf(14, True)).pack(pady=(8, 0))
        tk.Label(isi, text=f"Versi {VERSI}", bg=tema.PANEL, fg=tema.MUTED, font=tema.huruf(9)).pack()
        tk.Label(isi, text=PEMBUAT, bg=tema.PANEL, fg=tema.campur(tema.TTD, tema.PANEL, 0.8),
                 font=tema.huruf_ttd(self, 22)).pack(pady=(10, 0))
        tk.Label(isi, text=f"© {TAHUN} {PEMBUAT}. Hak cipta dilindungi.", bg=tema.PANEL, fg=tema.MUTED,
                 font=tema.huruf(8)).pack()
        tk.Frame(isi, bg=tema.GARIS, height=1).pack(fill="x", pady=12)
        tk.Label(isi, text="Sumber data: Dukcapil Kemendagri (penduduk), HERE via GIS Kemendagri (jalan),\n"
                           "OpenStreetMap (bangunan & jalan), Esri (nama tempat & peta).\n"
                           "Angka traffic, speed & density adalah estimasi dari data peta.",
                 bg=tema.PANEL, fg=tema.REDUP, font=tema.huruf(8), justify="center").pack()
        tema.Tombol(isi, "Tutup", w.destroy, jenis="utama", padx=24).pack(pady=(14, 0))
        w.update_idletasks()
        x = self.winfo_rootx() + (self.winfo_width() - w.winfo_width()) // 2
        y = self.winfo_rooty() + (self.winfo_height() - w.winfo_height()) // 3
        w.geometry(f"+{x}+{y}")
        tema.bilah_gelap(w, tema.PANEL)
        w.deiconify()
        w.bind("<Escape>", lambda _e: w.destroy())
        w.grab_set()

    # ================================================================ util
    def bg(self, fn, done=None, pesan=None):
        if pesan:
            self.log(pesan + "...")

        def run():
            try:
                self.q.put(("done", done, fn()))
            except Exception as e:
                self.q.put(("err", pesan or "Proses", e, traceback.format_exc()))
        threading.Thread(target=run, daemon=True).start()

    def _poll(self):
        try:
            while True:
                item = self.q.get_nowait()
                if item[0] == "done" and item[1]:
                    item[1](item[2])
                elif item[0] == "err":
                    self.log(f"GAGAL - {item[1]}: {item[2]}")
                    if item[1] in ("PROSES", "ANALISA"):
                        self._selesai()
                        messagebox.showerror(APP, f"Gagal:\n{item[2]}")
                elif item[0] == "log":
                    self.log(item[1])
                elif item[0] == "prog":
                    self.pb["value"] = item[1]
        except queue.Empty:
            pass
        self.after(100, self._poll)

    def log(self, s):
        self.l_status.configure(text=s)
        self.txt_log.configure(state="normal")
        self.txt_log.insert("end", f"{datetime.datetime.now():%H:%M:%S}  {s}\n")
        self.txt_log.see("end")
        self.txt_log.configure(state="disabled")

    def salin(self, teks, apa):
        self.clipboard_clear()
        self.clipboard_append(teks)
        self.update()
        self.log(f"Tersalin: {apa}. Tempel (Ctrl+V) di Excel.")

    def _sibuk(self, ya, teks=None):
        self.sibuk = ya
        st = "disabled" if ya else "normal"
        for b in (self.btn_proses, self.btn_ambil, self.btn_refresh):
            b.configure(state=st)
        if teks:
            self.btn_proses.configure(text=teks)

    def _selesai(self):
        self._sibuk(False, TEKS_PROSES)

    @staticmethod
    def _lbl(parent, teks, **grid):
        lb = ttk.Label(parent, text=teks, style="KartuLabel.TLabel")
        lb.grid(**grid)
        return lb

    @staticmethod
    def _isian(parent, satuan, width=8, **kw):
        fr = ttk.Frame(parent, style="Kartu.TFrame")
        e = ttk.Entry(fr, width=width, font=tema.huruf(10, True), **kw)
        e.pack(side="left")
        ttk.Label(fr, text=satuan, style="KartuMuted.TLabel").pack(side="left", padx=(6, 0))
        return fr, e

    # ================================================================ tab 1
    def _tab1(self):
        t = self.tab1
        G = 10
        t.columnconfigure(0, weight=1, uniform="k")
        t.columnconfigure(1, weight=1, uniform="k")
        t.rowconfigure(3, weight=1)

        # ---- Titik lokasi
        luar, f = tema.kartu(t, "Titik Lokasi")
        luar.grid(row=0, column=0, columnspan=2, sticky="ew")
        f.columnconfigure(1, weight=1)
        self._lbl(f, "Link Google Maps / koordinat", row=0, column=0, sticky="w", padx=(0, 12))
        self.e_koor = ttk.Entry(f)
        self.e_koor.grid(row=0, column=1, sticky="ew")
        self.e_koor.bind("<Return>", lambda _e: self.ambil_dan_deteksi())
        self.btn_ambil = tema.Tombol(f, "Ambil Koordinat dan Deteksi Wilayah", self.ambil_dan_deteksi, jenis="utama")
        self.btn_ambil.grid(row=0, column=2, padx=(8, 0))
        tema.Tombol(f, "Buka Maps", self.buka_maps).grid(row=0, column=3, padx=(6, 0))

        self._lbl(f, "Koordinat", row=1, column=0, sticky="w", pady=(8, 0))
        info = ttk.Frame(f, style="Kartu.TFrame")
        info.grid(row=1, column=1, columnspan=3, sticky="ew", pady=(8, 0))
        info.columnconfigure(2, weight=1)
        self.l_koor = ttk.Label(info, text="-", style="KartuNilai.TLabel", width=24)
        self.l_koor.grid(row=0, column=0, sticky="w")
        ttk.Label(info, text="Alamat", style="KartuLabel.TLabel").grid(row=0, column=1, padx=(12, 10))
        self.e_alamat = ttk.Entry(info)
        self.e_alamat.grid(row=0, column=2, sticky="ew")

        self._lbl(f, "Wilayah", row=2, column=0, sticky="sw", pady=(8, 4))
        w = ttk.Frame(f, style="Kartu.TFrame")
        w.grid(row=2, column=1, columnspan=3, sticky="ew", pady=(6, 0))
        for i in range(4):
            w.columnconfigure(i, weight=1, uniform="w")
        for i, lab in enumerate(("Provinsi", "Kota / Kabupaten", "Kecamatan", "Kelurahan / Desa")):
            ttk.Label(w, text=lab, style="KartuMuted.TLabel").grid(row=0, column=i, sticky="w",
                                                                   padx=(0 if i == 0 else 6, 0))
        self.cb_prov = FilterCombo(w, on_pick=self.pilih_prov)
        self.cb_kab = FilterCombo(w, on_pick=self.pilih_kab)
        self.cb_kec = FilterCombo(w, on_pick=self.pilih_kec)
        self.cb_kel = FilterCombo(w)
        for i, cb in enumerate((self.cb_prov, self.cb_kab, self.cb_kec, self.cb_kel)):
            cb.grid(row=1, column=i, sticky="ew", padx=(0 if i == 0 else 6, 0))

        # ---- Kriteria Jalan
        luar, j = tema.kartu(t, "Kriteria Jalan")
        luar.grid(row=1, column=0, sticky="nsew", pady=(G, 0), padx=(0, G // 2))
        j.columnconfigure(1, weight=1)
        j.columnconfigure(3, weight=1)
        self._lbl(j, "Traffic motor (5 menit)", row=0, column=0, sticky="w", pady=3)
        fr, self.e_traffic = self._isian(j, "motor")
        fr.grid(row=0, column=1, sticky="w", padx=(10, 16))
        self._lbl(j, "Speed motor", row=0, column=2, sticky="w")
        fr, self.e_speed = self._isian(j, "km/jam")
        fr.grid(row=0, column=3, sticky="w", padx=(10, 0))
        self._lbl(j, "Jalur depan toko", row=1, column=0, sticky="w", pady=3)
        self.cb_jalur = ttk.Combobox(j, values=JALUR, state="readonly", width=15)
        self.cb_jalur.set("Hilir Mudik")
        self.cb_jalur.grid(row=1, column=1, sticky="w", padx=(10, 16))
        self._lbl(j, "Separator & U-Turn", row=1, column=2, sticky="w")
        self.cb_sep = ttk.Combobox(j, values=SEPARATOR, state="readonly", width=15)
        self.cb_sep.set("Tidak ada")
        self.cb_sep.grid(row=1, column=3, sticky="w", padx=(10, 0))
        self.l_jalan_info = ttk.Label(j, text="Klik 'Ambil Koordinat dan Deteksi Wilayah' untuk mengisi otomatis.",
                                      style="KartuMuted.TLabel", wraplength=640, justify="left")
        self.l_jalan_info.grid(row=2, column=0, columnspan=4, sticky="w", pady=(6, 0))

        # ---- Kriteria Penduduk
        luar, p = tema.kartu(t, "Kriteria Penduduk")
        luar.grid(row=1, column=1, sticky="nsew", pady=(G, 0), padx=(G // 2, 0))
        p.columnconfigure(1, weight=1)
        p.columnconfigure(3, weight=1)
        self._lbl(p, "Density per kecamatan", row=0, column=0, sticky="w", pady=3)
        self.v_density = tk.StringVar()
        self.v_density.trace_add("write", lambda *_: self.hitung_market_share())
        fr, _e = self._isian(p, "penduduk", width=10, textvariable=self.v_density)
        fr.grid(row=0, column=1, sticky="w", padx=(10, 16))
        self._lbl(p, "Market share", row=0, column=2, sticky="w")
        self.l_ms = ttk.Label(p, text="-", style="KartuNilai.TLabel")
        self.l_ms.grid(row=0, column=3, sticky="w", padx=(10, 0))
        self._lbl(p, "Type perumahan", row=1, column=0, sticky="w", pady=3)
        fr = ttk.Frame(p, style="Kartu.TFrame")
        fr.grid(row=1, column=1, columnspan=3, sticky="w", padx=(10, 0))
        self.v_type = tk.StringVar(value="-")
        ttk.Label(fr, textvariable=self.v_type, style="KartuNilai.TLabel").pack(side="left")
        self.menu_type = tk.Menu(self, tearoff=0, bg=tema.FIELD, fg=tema.FG, activebackground=tema.AKSEN,
                                 activeforeground="#ffffff", bd=0, relief="flat")
        for tp in TYPE_PERUMAHAN:
            self.menu_type.add_command(label=tp, command=lambda tp=tp: self._set_type(tp, "dipilih manual"))
        b_ubah = tema.Tombol(fr, "ubah", jenis="teks", ukuran=8, padx=6, pady=1)
        b_ubah.configure(command=lambda b=b_ubah: self.menu_type.tk_popup(b.winfo_rootx(),
                                                                          b.winfo_rooty() + b.winfo_height()))
        b_ubah.pack(side="left", padx=(8, 0))
        self.l_pend_info = ttk.Label(p, text="Sumber: -", style="KartuMuted.TLabel", wraplength=640, justify="left")
        self.l_pend_info.grid(row=2, column=0, columnspan=4, sticky="w", pady=(6, 0))

        # ---- Aksi
        a = ttk.Frame(t)
        a.grid(row=2, column=0, columnspan=2, sticky="ew", pady=(G, 0))
        ttk.Label(a, text="Radius density", foreground=tema.MUTED).pack(side="left")
        self.cb_radius = ttk.Combobox(a, values=list(RADIUS), state="readonly", width=7)
        self.cb_radius.set("1 KM")
        self.cb_radius.pack(side="left", padx=(8, 10))
        self.cb_radius.bind("<<ComboboxSelected>>", lambda _e: (self.gambar_peta(), self.panaskan()))
        self.btn_proses = tema.Tombol(a, TEKS_PROSES, self.proses, jenis="utama", ukuran=10, padx=18, pady=5)
        self.btn_proses.pack(side="left")
        tema.Tombol(a, "Salin Titik Lokasi & Kriteria", self.salin_titik).pack(side="right")
        ttk.Checkbutton(a, text="Salin dengan satuan (Unit/Toko)", variable=self.v_satuan).pack(side="right", padx=12)

        # ---- Ringkasan hasil + peta
        def info_rk(h):
            self.l_rk_info = tk.Label(h, text="Belum diproses", bg=tema.PANEL, fg=tema.REDUP, font=tema.huruf(8))
            self.l_rk_info.pack(side="right")
        luar, r = tema.kartu(t, "Ringkasan Hasil", kanan=info_rk)
        luar.grid(row=3, column=0, sticky="nsew", pady=(G, 0), padx=(0, G // 2))
        r.columnconfigure(0, weight=1, uniform="rk")
        r.columnconfigure(1, weight=1, uniform="rk")
        r.rowconfigure(0, weight=1)
        r.rowconfigure(1, weight=1)
        self.rk = {}
        TILE = "#292e36"
        for i, z in enumerate(geo.ZONA):
            tl = tk.Frame(r, bg=TILE, highlightthickness=1, highlightbackground=tema.GARIS)
            tl.grid(row=i // 2, column=i % 2, sticky="nsew", padx=(0 if i % 2 == 0 else 4, 0 if i % 2 else 4),
                    pady=(0 if i < 2 else 4, 0 if i >= 2 else 4))
            atas = tk.Frame(tl, bg=TILE)
            atas.pack(fill="x", padx=10, pady=(8, 0))
            tk.Label(atas, text="●", bg=TILE, fg=tema.ZONA_WARNA[z], font=tema.huruf(9)).pack(side="left")
            tk.Label(atas, text=f"Zona {z.title()}", bg=TILE, fg=tema.MUTED, font=tema.huruf(9, True)).pack(
                side="left", padx=(4, 0))
            jl = tk.Label(atas, text="", bg=TILE, fg=tema.REDUP, font=tema.huruf(8))
            jl.pack(side="right")
            dn = tk.Label(tl, text="-", bg=TILE, fg=tema.FG, font=tema.huruf(16, True), anchor="w")
            dn.pack(fill="x", padx=10)
            mk = tk.Label(tl, text="density · market -", bg=TILE, fg=tema.MUTED, font=tema.huruf(8), anchor="w")
            mk.pack(fill="x", padx=10, pady=(0, 8))
            self.rk[z] = (dn, mk, jl)
        bawah = ttk.Frame(r, style="Kartu.TFrame")
        bawah.grid(row=2, column=0, columnspan=2, sticky="ew", pady=(8, 0))
        ttk.Label(bawah, text="Total market density", style="KartuLabel.TLabel").pack(side="left")
        self.l_rk_total = ttk.Label(bawah, text="-", style="KartuBesar.TLabel")
        self.l_rk_total.pack(side="left", padx=(10, 0))
        self.l_rk_faktor = ttk.Label(bawah, text="", style="KartuMuted.TLabel")
        self.l_rk_faktor.pack(side="right")

        def info_peta(h):
            tk.Label(h, text="Peta: Esri, HERE, Garmin, © OpenStreetMap", bg=tema.PANEL, fg=tema.REDUP, font=tema.huruf(7)).pack(
                side="right")
        luar, pk = tema.kartu(t, "Peta Lokasi & Zona", kanan=info_peta)
        luar.grid(row=3, column=1, sticky="nsew", pady=(G, 0), padx=(G // 2, 0))
        self.peta = tk.Canvas(pk, bg="#15171b", highlightthickness=0, height=200)
        self.peta.pack(fill="both", expand=True)
        self.peta.bind("<Configure>", lambda _e: self.gambar_peta())

    # ================================================================ peta mini
    def gambar_peta(self):
        """Peta gelap (CARTO) + lingkaran radius + garis pembagi 4 zona. Digambar ulang dengan jeda kecil."""
        if self._peta_after:
            self.after_cancel(self._peta_after)
        self._peta_after = self.after(150, self._gambar_peta)

    def _gambar_peta(self):
        self._peta_after = None
        c = self.peta
        c.delete("all")
        w, h = c.winfo_width(), c.winfo_height()
        if w < 40 or h < 40:
            return
        if self.lat is None:
            c.create_text(w / 2, h / 2, text="Peta tampil setelah koordinat diambil", fill=tema.REDUP,
                          font=tema.huruf(9))
            return
        rad = RADIUS[self.cb_radius.get()]
        r = 0.40 * min(w, h)                                   # radius lingkaran di layar (px)
        res = rad / math.cos(math.radians(self.lat)) / r       # meter Web Mercator per piksel
        kunci = (round(self.lat, 6), round(self.lon, 6), rad, w, h)
        img = self._tile.get(kunci)
        if img:
            c.create_image(0, 0, image=img, anchor="nw")
        else:
            self._ambil_peta(kunci, res)
        cx, cy = w / 2, h / 2
        for sudut in (45, 135, 225, 315):  # batas zona
            t = math.radians(sudut)
            c.create_line(cx, cy, cx + math.sin(t) * r, cy - math.cos(t) * r, fill=tema.GARIS_KUAT, dash=(4, 3))
        c.create_oval(cx - r, cy - r, cx + r, cy + r, outline=tema.AKSEN, width=2)
        for zn, sudut in (("UTARA", 0), ("TIMUR", 90), ("SELATAN", 180), ("BARAT", 270)):
            t = math.radians(sudut)
            c.create_text(cx + math.sin(t) * r * 0.62, cy - math.cos(t) * r * 0.62, text=zn.title(),
                          fill=tema.ZONA_WARNA[zn], font=tema.huruf(9, True))
        if self._ikon_kecil:
            c.create_image(cx, cy, image=self._ikon_kecil, anchor="s")
        c.create_text(w - 8, h - 6, text=f"Radius {self.cb_radius.get()}", anchor="se", fill=tema.MUTED,
                      font=tema.huruf(8))

    def _ambil_peta(self, kunci, res):
        """Satu gambar peta (PNG) dari layanan Esri World Dark Gray, pas seukuran kanvas."""
        if kunci in self._tile_minta:
            return
        self._tile_minta.add(kunci)
        lat, lon, _rad, w, h = kunci
        mx = lon * 20037508.34 / 180
        my = math.log(math.tan(math.pi / 4 + math.radians(lat) / 2)) * 6378137
        bbox = f"{mx - w / 2 * res},{my - h / 2 * res},{mx + w / 2 * res},{my + h / 2 * res}"
        url = PETA_URL + "?" + urllib.parse.urlencode({"bbox": bbox, "bboxSR": 3857, "imageSR": 3857,
                                                         "size": f"{w},{h}", "format": "png", "f": "image"})

        def kerja():
            try:
                req = urllib.request.Request(url, headers={"User-Agent": net.UA})
                with urllib.request.urlopen(req, timeout=20) as resp:
                    data = resp.read()
                self.q.put(("done", lambda d: self._peta_jadi(kunci, d), data))
            except Exception:
                self.q.put(("done", lambda _d: self._tile_minta.discard(kunci), None))
        threading.Thread(target=kerja, daemon=True).start()

    def _peta_jadi(self, kunci, data):
        self._tile_minta.discard(kunci)
        try:
            self._tile[kunci] = tk.PhotoImage(data=base64.b64encode(data))
        except tk.TclError:
            return
        if len(self._tile) > 12:  # simpan beberapa gambar terakhir saja
            self._tile.pop(next(iter(self._tile)))
        self.gambar_peta()

    def _isi_ringkasan(self):
        if not self.zona:
            for z in geo.ZONA:
                dn, mk, jl = self.rk[z]
                dn.configure(text="-")
                mk.configure(text="density · market -")
                jl.configure(text="")
            self.l_rk_total.configure(text="-")
            self.l_rk_info.configure(text="Belum diproses")
            return
        for z in geo.ZONA:
            d = self.zona[z]
            dn, mk, jl = self.rk[z]
            dn.configure(text=f"{fmt(d['density'])}")
            mk.configure(text=f"unit density  ·  market {fmt(d.get('market', 0))} unit ({self.cb_akses[z].get().lower()})")
            jl.configure(text=f"{len(d['rows'])} jalan")
        self.l_rk_total.configure(text=self.l_total.cget("text"))
        rp = getattr(self, "_radius_pakai", 0)
        lebih = f"  ·  nama jalan dicari sampai {fmt(rp)} m" if rp > RADIUS[self.cb_radius.get()] else ""
        self.l_rk_info.configure(text=f"Radius {self.cb_radius.get()}{lebih}")

    # ================================================================ tab 2
    def _tab2(self):
        t = self.tab2
        self.tree_zona, self.l_dens, self.l_mkt, self.cb_akses, self.kolom_klik = {}, {}, {}, {}, {}
        top = ttk.Frame(t)
        top.pack(fill="x", pady=(0, 8))
        self.l_radius_judul = tk.Label(top, text="Density / Kepadatan Penduduk", bg=tema.BG, fg=tema.FG,
                                       font=tema.huruf(11, True))
        self.l_radius_judul.pack(side="left")
        tk.Label(top, text="Klik sel lalu Ctrl+C untuk menyalin  ·  klik dua kali untuk mengubah", bg=tema.BG,
                 fg=tema.REDUP, font=tema.huruf(8)).pack(side="left", padx=14, pady=(3, 0))
        tema.Tombol(top, "Export Excel", self.ekspor).pack(side="right")
        tema.Tombol(top, "Salin Ringkasan", self.salin_ringkas).pack(side="right", padx=6)

        grid = ttk.Frame(t)
        grid.pack(fill="both", expand=True)
        grid.rowconfigure(0, weight=1)
        for i, z in enumerate(geo.ZONA):
            grid.columnconfigure(i, weight=1, uniform="zona")
            warna = tema.ZONA_WARNA[z]

            def kepala(h, z=z, warna=warna):
                tk.Label(h, text="●", bg=tema.PANEL, fg=warna, font=tema.huruf(10)).pack(side="left")
                tk.Label(h, text=f"Zona {z.title()}", bg=tema.PANEL, fg=tema.FG, font=tema.huruf(10, True)).pack(
                    side="left", padx=(4, 0))
                tema.Tombol(h, "Salin unit", lambda: self.salin_kolom(z, "unit"), jenis="teks", ukuran=8, padx=6,
                            pady=1).pack(side="right")
                tema.Tombol(h, "Salin jalan", lambda: self.salin_kolom(z, "nama"), jenis="teks", ukuran=8, padx=6,
                            pady=1).pack(side="right", padx=(0, 2))
            luar, body = tema.kartu(grid, kanan=kepala, garis_warna=warna, pad=(10, 6))
            luar.grid(row=0, column=i, sticky="nsew", padx=(0 if i == 0 else 4, 0 if i == 3 else 4))

            tf = ttk.Frame(body, style="Kartu.TFrame")
            tf.pack(fill="both", expand=True)
            tv = ttk.Treeview(tf, columns=("no", "nama", "unit"), show="headings", selectmode="extended")
            sb = ttk.Scrollbar(tf, orient="vertical", command=tv.yview)

            def gulir(a, b, sb=sb):
                sb.set(a, b)
                if float(a) <= 0.0 and float(b) >= 1.0:
                    sb.pack_forget()
                elif not sb.winfo_ismapped():
                    sb.pack(side="right", fill="y")
            tv.configure(yscrollcommand=gulir)
            tv.heading("no", text="No")
            tv.heading("nama", text="Nama Jalan / Gang", anchor="w")
            tv.heading("unit", text="Hunian", anchor="e")
            tv.column("no", width=34, anchor="center", stretch=False)
            tv.column("nama", width=150)
            tv.column("unit", width=80, anchor="e", stretch=False)
            tv.tag_configure("ganjil", background="#282c34")
            tv.tag_configure("baru", foreground=tema.REDUP)
            tv.pack(side="left", fill="both", expand=True)
            tv.bind("<Double-1>", lambda e, z=z: self.edit_zona(e, z))
            tv.bind("<Button-1>", lambda e, z=z: self.kolom_klik.__setitem__(z, self.tree_zona[z].identify_column(e.x)))
            tv.bind("<Control-c>", lambda e, z=z: self.salin_sel(z))
            tv.bind("<Control-C>", lambda e, z=z: self.salin_sel(z))
            self.tree_zona[z] = tv

            tk.Frame(body, bg=tema.GARIS, height=1).pack(fill="x", pady=(6, 6))
            s = ttk.Frame(body, style="Kartu.TFrame")
            s.pack(fill="x")
            s.columnconfigure(1, weight=1)
            ttk.Label(s, text="Density", style="KartuLabel.TLabel").grid(row=0, column=0, sticky="w")
            self.l_dens[z] = ttk.Label(s, text="-", style="KartuNilai.TLabel")
            self.l_dens[z].grid(row=0, column=1, sticky="e")
            ttk.Label(s, text="Akses transportasi", style="KartuLabel.TLabel").grid(row=1, column=0, sticky="w")
            cb = ttk.Combobox(s, values=list(AKSES_PCT), state="readonly", width=8)
            cb.set("MUDAH")
            cb.grid(row=1, column=1, sticky="e", pady=3)
            cb.bind("<<ComboboxSelected>>", lambda _e: self.hitung_market())
            self.cb_akses[z] = cb
            ttk.Label(s, text="Market density", style="KartuLabel.TLabel").grid(row=2, column=0, sticky="w")
            self.l_mkt[z] = ttk.Label(s, text="-", style="KartuNilai.TLabel")
            self.l_mkt[z].grid(row=2, column=1, sticky="e")

        bot = ttk.Frame(t)
        bot.pack(fill="x", pady=(8, 0))
        tk.Label(bot, text="Total market density", bg=tema.BG, fg=tema.MUTED, font=tema.huruf(10)).pack(side="left")
        self.l_total = tk.Label(bot, text="-", bg=tema.BG, fg=tema.NILAI, font=tema.huruf(13, True))
        self.l_total.pack(side="left", padx=10)
        tk.Label(bot, text="Market density = Density × 75% (akses mudah) atau 50% (akses sulit)", bg=tema.BG,
                 fg=tema.REDUP, font=tema.huruf(8)).pack(side="right")

    # ================================================================ tab 3
    def _tab3(self):
        t = self.tab3
        top = ttk.Frame(t)
        top.pack(fill="x", pady=(0, 8))
        tk.Label(top, text="Faktor / Market Pendukung  ·  Radius 500m", bg=tema.BG, fg=tema.FG,
                 font=tema.huruf(11, True)).pack(side="left")
        ttk.Label(top, text="Kelas Jalan", foreground=tema.MUTED).pack(side="left", padx=(24, 8))
        self.cb_kelas = ttk.Combobox(top, values=KELAS_JALAN, state="readonly", width=16)
        self.cb_kelas.set("-")
        self.cb_kelas.pack(side="left")
        self.cb_kelas.bind("<<ComboboxSelected>>", lambda _e: self.isi_faktor())
        self.l_kelas_info = tk.Label(top, text="", bg=tema.BG, fg=tema.REDUP, font=tema.huruf(8))
        self.l_kelas_info.pack(side="left", padx=8)
        tema.Tombol(top, "Export Excel", self.ekspor).pack(side="right")
        tema.Tombol(top, "Salin Faktor Pendukung", self.salin_faktor).pack(side="right", padx=6)
        tk.Label(top, text="klik dua kali butir untuk mengubah", bg=tema.BG, fg=tema.REDUP,
                 font=tema.huruf(8)).pack(side="right", padx=10)

        body = ttk.Frame(t)
        body.pack(fill="both", expand=True)
        body.columnconfigure(0, weight=1, uniform="f")
        body.columnconfigure(1, weight=1, uniform="f")
        grup = {kode: (judul, items) for kode, judul, items in faktor.STRUKTUR}
        susunan = [(0, 0, "VII.II", 4), (0, 1, "VII.III", 2), (1, 0, "VII.IV", 6)]   # (kolom, baris, grup, bobot)
        kiri = ttk.Frame(body)
        kiri.grid(row=0, column=0, sticky="nsew", padx=(0, 5))
        kanan = ttk.Frame(body)
        kanan.grid(row=0, column=1, sticky="nsew", padx=(5, 0))
        body.rowconfigure(0, weight=1)
        self.f_status, self.f_butir = {}, {}
        for kol, baris, kode, bobot in susunan:
            induk = kiri if kol == 0 else kanan
            induk.columnconfigure(0, weight=1)
            induk.rowconfigure(baris, weight=bobot)
            judul, items = grup[kode]
            luar = tk.Frame(induk, bg=tema.PANEL, highlightthickness=1, highlightbackground=tema.GARIS)
            luar.grid(row=baris, column=0, sticky="nsew", pady=(0 if baris == 0 else 10, 0))
            h = tk.Frame(luar, bg=tema.PANEL)
            h.pack(fill="x", padx=14, pady=(10, 4))
            tk.Label(h, text=judul, bg=tema.PANEL, fg=tema.FG, font=tema.huruf(12, True)).pack(side="left")
            st = tk.Label(h, text="", bg=tema.PANEL, font=tema.huruf(8, True), padx=8, pady=1)
            st.pack(side="left", padx=10)
            self.f_status[kode] = st
            for i, (k, _label) in enumerate(items):
                self._butir_faktor(luar, k, garis=i > 0)
        self.isi_faktor()

    def _butir_faktor(self, induk, k, garis):
        """Satu butir faktor: judul + jumlah di kanan, daftar nama (bungkus otomatis) di bawah."""
        if garis:
            tk.Frame(induk, bg=tema.GARIS, height=1).pack(fill="x", padx=14)
        f = tk.Frame(induk, bg=tema.PANEL, cursor="hand2")
        f.pack(fill="both", expand=True, padx=14, pady=(6, 6))
        a = tk.Frame(f, bg=tema.PANEL)
        a.pack(fill="x")
        jdl = tk.Label(a, text=faktor.LABEL[k], bg=tema.PANEL, fg=tema.FG, font=tema.huruf(10, True))
        jdl.pack(side="left")
        jml = tk.Label(a, text="", bg=tema.PANEL, fg=tema.NILAI, font=tema.huruf(10, True))
        jml.pack(side="right")
        nama = tk.Label(f, text="", bg=tema.PANEL, fg=tema.MUTED, font=tema.huruf(9), justify="left", anchor="nw")
        nama.pack(fill="both", expand=True, pady=(2, 0))
        f.bind("<Configure>", lambda e, w=nama: w.configure(wraplength=max(200, e.width - 4)))
        for w in (f, a, jdl, jml, nama):
            w.bind("<Double-1>", lambda _e, kk=k: self.edit_faktor(kk))
            w.bind("<Enter>", lambda _e, ws=(f, a, jdl, jml, nama): [x.configure(bg=tema.HOVER) for x in ws])
            w.bind("<Leave>", lambda _e, ws=(f, a, jdl, jml, nama): [x.configure(bg=tema.PANEL) for x in ws])
        self.f_butir[k] = (jml, nama)

    # ================================================================ refresh
    def refresh(self):
        if self.sibuk:
            return
        with self._kunci_pra:    # buang hasil lokasi lama yang sudah selesai (hemat memori)
            self._futs = {k: f for k, f in self._futs.items() if not f.done()}
            self._tampil.clear()
        self._reset_state()
        for e in (self.e_koor, self.e_alamat, self.e_traffic, self.e_speed):
            e.delete(0, "end")
        self.l_koor.configure(text="-")
        for cb in (self.cb_kab, self.cb_kec, self.cb_kel):
            cb.isi([])
        self.cb_prov.set("")
        self.cb_prov._kode = None
        self.cb_jalur.set("Hilir Mudik")
        self.cb_sep.set("Tidak ada")
        self.cb_radius.set("1 KM")
        self.v_density.set("")
        self.v_type.set("-")
        self._alasan_type = "-"
        self.l_jalan_info.configure(text="Klik 'Ambil Koordinat' untuk mengisi otomatis.")
        self.l_pend_info.configure(text="Sumber: -")
        self.cb_kelas.set("-")
        self.l_kelas_info.configure(text="")
        for z in geo.ZONA:
            self.tree_zona[z].delete(*self.tree_zona[z].get_children())
            self.l_dens[z].configure(text="-")
            self.l_mkt[z].configure(text="-")
            self.cb_akses[z].set("MUDAH")
        self.l_total.configure(text="-")
        self.l_radius_judul.configure(text="Density / Kepadatan Penduduk")
        self._isi_ringkasan()
        self.gambar_peta()
        self.isi_faktor()
        self.pb["value"] = 0
        self.nb.select(self.tab1)
        self.e_koor.focus_set()
        self.log("— Refresh: siap untuk lokasi baru —")

    # ================================================================ wilayah manual
    def pilih_prov(self, kode):
        self.cb_kab.isi([])
        self.cb_kec.isi([])
        self.cb_kel.isi([])
        if kode:
            self.bg(lambda: wilayah.kabupaten(kode), self.cb_kab.isi, "Memuat kota/kabupaten")

    def pilih_kab(self, kode):
        self.cb_kec.isi([])
        self.cb_kel.isi([])
        if kode:
            self.bg(lambda: wilayah.kecamatan(kode), self.cb_kec.isi, "Memuat kecamatan")

    def pilih_kec(self, kode):
        self.cb_kel.isi([])
        if kode:
            self.bg(lambda: wilayah.kelurahan(kode), self.cb_kel.isi, "Memuat kelurahan/desa")
            no = wilayah.kode_dukcapil(kode)
            self.bg(lambda: penduduk.kecamatan(*no), self._isi_penduduk, "Mengambil data penduduk terbaru")

    def _isi_penduduk(self, p):
        if self.analisa is not None:
            self.analisa["penduduk"] = p
        else:
            self.analisa_penduduk = p
        self.v_density.set(fmt(p["jumlah_penduduk"]))
        self._tulis_info_penduduk(p)

    def hitung_market_share(self):
        d = angka(self.v_density.get())
        self.l_ms.configure(text=f"{fmt(round(d / PEMBAGI_MARKET_SHARE))}  Ban Per Bulan" if d else "-")

    def _set_type(self, tp, alasan):
        self.v_type.set(tp)
        self._alasan_type = alasan
        self._tulis_info_penduduk()

    def _tulis_info_penduduk(self, p=None):
        p = p or (self.analisa or {}).get("penduduk")
        teks = ""
        if p:
            luas = f", luas {p['luas_km2']} km²" if p.get("luas_km2") else ""
            teks = f"Sumber penduduk: {p['sumber']}{luas}, diambil {p['diambil']}\n"
        teks += f"Type perumahan: {self._alasan_type}"
        self.l_pend_info.configure(text=teks)

    # ================================================================ ambil koordinat + analisa
    def ambil_dan_deteksi(self, lanjut=None):
        if self.sibuk:
            return
        teks = self.e_koor.get().strip()
        if not teks:
            messagebox.showwarning(APP, "Tempel link Google Maps atau isi koordinat dulu.")
            return
        self._sibuk(True)
        q = self.q

        def kerja():
            q.put(("log", "Membaca koordinat..."))
            q.put(("prog", 5))
            lat, lon = geo.resolve_input(teks)
            q.put(("log", f"Koordinat: {lat:.7f}, {lon:.7f}"))
            q.put(("prog", 15))
            a = lokasi.analisa(lat, lon, log=lambda s: q.put(("log", s)))
            kp = f"{a['wilayah']['no_prop']:02d}"
            kk = f"{kp}.{a['wilayah']['no_kab']:02d}"
            a["_lists"] = (wilayah.provinsi(), wilayah.kabupaten(kp), wilayah.kecamatan(kk),
                           wilayah.kelurahan(a["wilayah"]["kode_kec"]))
            return a

        def selesai(a):
            self.analisa = a
            self.lat, self.lon = a["lat"], a["lon"]
            self.l_koor.configure(text=f"{self.lat:.7f}, {self.lon:.7f}")
            self.e_alamat.delete(0, "end")
            self.e_alamat.insert(0, a["alamat"])
            w = a["wilayah"]
            lp, lk, lc, ll = a["_lists"]
            kp = f"{w['no_prop']:02d}"
            kk = f"{kp}.{w['no_kab']:02d}"
            self.cb_prov.isi(lp)
            self.cb_prov.pilih_kode(kp)
            self.cb_kab.isi(lk)
            self.cb_kab.pilih_kode(kk)
            self.cb_kec.isi(lc)
            self.cb_kec.pilih_kode(w["kode_kec"])
            self.cb_kel.isi(ll)
            if not self.cb_kel.pilih_kode(w["kode_kel"]):
                for k, n in ll:
                    if n.lower() == (w.get("nama_kel") or "").lower():
                        self.cb_kel.pilih_kode(k)
            # Kriteria Jalan
            j = a["jalan"]
            for e, v in ((self.e_traffic, j["traffic"]), (self.e_speed, j["speed"])):
                e.delete(0, "end")
                e.insert(0, str(v))
            self.cb_jalur.set(j["jalur"])
            self.cb_sep.set(j["separator"])
            self.cb_kelas.set(j["kelas"])
            self.l_kelas_info.configure(text=f"otomatis · {j['nama'] or 'jalan depan toko'}")
            self.l_jalan_info.configure(
                text=f"Jalan depan toko: {j['nama'] or '-'} · {j['kelas']} · {j.get('alasan', '')} · {j['sumber']}.\n"
                     "Traffic & Speed = ESTIMASI dari kelas jalan, lajur, kepadatan penduduk & jaringan jalan sekitar. "
                     "Ganti dengan hitungan lapangan bila ada.")
            # Kriteria Penduduk
            self.v_density.set(fmt(a["penduduk"]["jumlah_penduduk"]))
            self._set_type(a["type_perumahan"], a["alasan_type"])
            self.isi_faktor()
            self.gambar_peta()
            self.pb["value"] = 100
            self.log(f"Lokasi:{w['nama_kel']}, Kec. {w['nama_kec']}, {w['nama_kab']} · siap PROSES")
            self._selesai()
            self.panaskan()     # density & faktor mulai dihitung di latar belakang
            if lanjut:
                lanjut()
        self.bg(kerja, selesai, "ANALISA")

    def buka_maps(self):
        if self.lat is not None:
            webbrowser.open(f"https://www.google.com/maps/search/?api=1&query={self.lat},{self.lon}")
        elif self.e_koor.get().startswith("http"):
            webbrowser.open(self.e_koor.get().strip())

    # ================================================================ proses latar belakang
    def _sekali(self, kunci, fn):
        """Jalankan fn sekali per kunci; pemanggil lain dengan kunci sama menunggu hasil yang sama.
        Gagal = dihapus, supaya bisa dicoba lagi."""
        with self._kunci_pra:
            f = self._futs.get(kunci)
            pemilik = f is None
            if pemilik:
                f = Future()
                self._futs[kunci] = f
        if pemilik:
            try:
                f.set_result(fn())
            except BaseException as e:
                with self._kunci_pra:
                    if self._futs.get(kunci) is f:
                        del self._futs[kunci]
                f.set_exception(e)
        return f.result()

    def panaskan(self):
        """Mulai menghitung density + faktor di latar belakang untuk radius terpilih (tanpa log),
        supaya saat PROSES diklik hasilnya sudah (hampir) siap."""
        if self.lat is None:
            return
        lat, lon = self.lat, self.lon
        radius = RADIUS[self.cb_radius.get()]
        kunci = ("hasil", round(lat, 7), round(lon, 7), radius)
        with self._kunci_pra:
            if kunci in self._futs:
                return

        def jalan():
            try:
                self._sekali(kunci, lambda: self._hitung_semua(lat, lon, radius, kunci))
            except Exception:
                pass   # PROSES nanti mencoba lagi dan menampilkan kesalahannya
        threading.Thread(target=jalan, daemon=True).start()
        # tempat usaha tidak tergantung radius: cari bersamaan
        threading.Thread(target=lambda: self._coba(lambda: self._tempat(lat, lon)), daemon=True).start()

    @staticmethod
    def _coba(fn):
        try:
            fn()
        except Exception:
            pass

    def _hitung_semua(self, lat, lon, radius, kunci):
        """Density 4 zona + faktor pendukung. Log & progres hanya tampil bila PROSES sedang menunggu kunci ini."""
        q = self.q
        prog = {"n": 0, "tot": 120}

        def log(s):
            if kunci in self._tampil:
                q.put(("log", s))

        def bar(v):
            if kunci in self._tampil:
                q.put(("prog", v))

        def step():
            prog["n"] += 1
            bar(min(99, 20 + 80 * prog["n"] / prog["tot"]))

        def unduh(r):
            return self._sekali(("osm", round(lat, 7), round(lon, 7), r), lambda: (
                osm.ambil(lat, lon, r, 1000, log=log), osm.jalan_kemendagri(lat, lon, r)))

        # Kalau hasil masih banyak gang, radius pencarian dinaikkan +250 m (maks 2x).
        # Data diambil sekali lagi di radius terbesar lalu disaring, supaya hanya 2x unduh paling banyak.
        coba = [radius + i * TAMBAH_RADIUS for i in range(MAKS_TAMBAH_RADIUS + 1)]
        ambil_r, pg_lalu = 0, 1.0
        for n, r in enumerate(coba):
            if r > ambil_r:
                ambil_r = radius if n == 0 else coba[-1]
                log(f"Mengambil bangunan & jalan OpenStreetMap (radius {ambil_r} m)...")
                bar(5)
                (semua_b, jalan, poi_osm), jalan_here = unduh(ambil_r)
                log(f"{fmt(len(semua_b))} bangunan, {len(jalan)} ruas jalan")
                bar(20)
            bangunan = [b for b in semua_b if geo.dist_m(lat, lon, b[0], b[1]) <= r]
            zona, info = density.hitung(lat, lon, bangunan, jalan, jalan_here, TAMBAH_HUNIAN_PCT, 75,
                                        log=log, progress=step)
            pg = info["porsi_gang"]
            log(f"  Radius {r} m: {info['ruas_digabung']} gang digabung ke jalan induk, "
                f"kekurangan jalan bernama terbanyak {pg:.0%}")
            if pg <= BATAS_GANG or n == len(coba) - 1 or (n and pg > pg_lalu - 0.05):
                break   # sudah cukup, sudah maksimal, atau memperluas radius tidak membantu
            pg_lalu = pg
            log(f"  Jalan bernama masih kurang -> radius pencarian dinaikkan ke {coba[n + 1]} m")
        log("Mencari tempat usaha sekitar...")
        tempat = self._tempat(lat, lon, step)
        hf = faktor.kelompokkan(tempat + poi_osm, lat, lon, 1000)
        return zona, info, hf, len(bangunan), r

    def _tempat(self, lat, lon, progress=None):
        """Tempat usaha sekitar (sekali per lokasi; dipakai bersama oleh proses latar belakang & PROSES)."""
        return self._sekali(("tempat", round(lat, 7), round(lon, 7)),
                            lambda: esri.tempat_sekitar(lat, lon, 1000, progress=progress))

    # ================================================================ proses
    def proses(self):
        if self.sibuk:
            return
        if self.analisa is None:
            if not self.e_koor.get().strip():
                messagebox.showwarning(APP, "Tempel link Google Maps atau isi koordinat dulu.")
                return
            self.ambil_dan_deteksi(lanjut=self.proses)
            return
        self._sibuk(True, "Sedang memproses...")
        self.pb["value"] = 0
        lat, lon = self.lat, self.lon
        radius = RADIUS[self.cb_radius.get()]
        kunci = ("hasil", round(lat, 7), round(lon, 7), radius)

        def kerja():
            with self._kunci_pra:
                f = self._futs.get(kunci)
                jalan_dulu = f is not None
                self._tampil.add(kunci)     # tampilkan log & progres (juga bila sudah jalan di latar belakang)
            if jalan_dulu and f.done() and f.exception() is None:
                self.q.put(("log", "Hasil sudah dihitung di latar belakang."))
            elif jalan_dulu:
                self.q.put(("log", "Melanjutkan proses yang sudah berjalan di latar belakang..."))
            return self._sekali(kunci, lambda: self._hitung_semua(lat, lon, radius, kunci))

        def selesai(res):
            zona, info, hf, nb, r_pakai = res
            self._radius_pakai = r_pakai
            self.zona, self.hasil_faktor = zona, hf
            if self.cb_kelas.get() not in KELAS_JALAN:
                self.cb_kelas.set(info["kelas_jalan_saran"])
                self.l_kelas_info.configure(text="otomatis · peta OSM")
            self.sumber = [
                self.l_pend_info.cget("text").split("\n")[0],
                f"Bangunan & jalan: OpenStreetMap ({fmt(nb)} bangunan, radius {self.cb_radius.get()}"
                + (f", pencarian nama jalan diperluas ke {r_pakai} m" if r_pakai > radius else "") + ")",
                "Nama jalan: OSM, Kemendagri (HERE) & Esri; gang tanpa nama diberi nomor",
                "Tempat usaha: Esri World Geocoding + OpenStreetMap",
                f"Dibuat: {datetime.datetime.now():%d-%m-%Y %H:%M} dengan {APP} v{VERSI} — {PEMBUAT}",
            ]
            self.isi_zona()
            self.isi_faktor()
            self.pb["value"] = 100
            self.log("SELESAI. Lihat tab Density dan Faktor Pendukung.")
            self._selesai()
            self.nb.select(self.tab2)
        self.bg(kerja, selesai, "PROSES")

    # ================================================================ density
    def isi_zona(self):
        self.l_radius_judul.configure(text=f"Density / Kepadatan Penduduk  ·  Radius {self.cb_radius.get()}")
        for z in geo.ZONA:
            d = self.zona[z]
            d["density"] = sum(u for _, u in d["rows"])
            tv = self.tree_zona[z]
            tv.delete(*tv.get_children())
            for i, (nm, u) in enumerate(d["rows"]):
                tv.insert("", "end", iid=str(i), values=(f"{i + 1}", nm, f"{fmt(u)} Unit"),
                          tags=("ganjil",) if i % 2 else ())
            tv.insert("", "end", iid="baru", values=("+", "tambah jalan", ""), tags=("baru",))
            self.l_dens[z].configure(text=f"{fmt(d['density'])} Unit")
        self.hitung_market()

    def hitung_market(self):
        if not self.zona:
            return
        total = 0
        for z in geo.ZONA:
            d = self.zona[z]
            d["market"] = int(round(d["density"] * AKSES_PCT[self.cb_akses[z].get()] / 100))
            self.l_mkt[z].configure(text=f"{fmt(d['market'])} Unit")
            total += d["market"]
        self.l_total.configure(text=f"{fmt(total)} Unit")
        self._isi_ringkasan()

    def _editor(self, tv, item, col, nilai, simpan):
        x, y, w, h = tv.bbox(item, col)
        e = ttk.Entry(tv)
        e.insert(0, nilai)
        e.select_range(0, "end")
        e.place(x=x, y=y, width=max(w, 120), height=h)
        e.focus_set()

        def ok(_=None):
            v = e.get()
            e.destroy()
            simpan(v)
        e.bind("<Return>", ok)
        e.bind("<FocusOut>", ok)
        e.bind("<Escape>", lambda _: e.destroy())

    def edit_zona(self, ev, z):
        if not self.zona:
            return
        tv = self.tree_zona[z]
        item, col = tv.identify_row(ev.y), tv.identify_column(ev.x)
        if not item or col not in ("#2", "#3"):
            return
        rows = self.zona[z]["rows"]
        i = len(rows) if item == "baru" else int(item)
        cur = rows[i] if i < len(rows) else ("", 0)

        def simpan(v):
            nm, u = cur
            if col == "#2":
                nm = v.strip()
            else:
                u = angka(v)
            if i < len(rows):
                rows[i] = (nm, u)
            elif nm or u:
                rows.append((nm, u))
            self.zona[z]["rows"] = [r for r in rows if r[0] or r[1]]
            self.isi_zona()
        self._editor(tv, item, col, cur[0] if col == "#2" else str(cur[1] or ""), simpan)

    def _nilai_unit(self, u):
        return f"{fmt(u)} Unit" if self.v_satuan.get() else str(u)

    def salin_kolom(self, z, kol):
        if not self._cek_zona():
            return
        rows = self.zona[z]["rows"]
        teks = "\n".join(nm for nm, _ in rows) if kol == "nama" else "\n".join(self._nilai_unit(u) for _, u in rows)
        self.salin(teks, f"Zona {z.title()} - {'nama jalan' if kol == 'nama' else 'jumlah hunian'} ({len(rows)} baris)")

    def salin_sel(self, z):
        """Ctrl+C: salin kolom yang diklik dari baris terpilih (nama jalan atau jumlah hunian)."""
        if not self.zona:
            return "break"
        tv = self.tree_zona[z]
        rows = self.zona[z]["rows"]
        pilih = [int(i) for i in tv.selection() if i.isdigit() and int(i) < len(rows)]
        if not pilih:
            return "break"
        if self.kolom_klik.get(z, "#2") == "#3":
            teks = "\n".join(self._nilai_unit(rows[i][1]) for i in pilih)
        else:
            teks = "\n".join(rows[i][0] for i in pilih)
        self.salin(teks, f"{len(pilih)} sel Zona {z.title()}")
        return "break"

    # ================================================================ faktor
    def isi_faktor(self):
        ada_hasil = bool(self.zona)
        for kode, judul, items in faktor.STRUKTUR:
            st = faktor.status_grup(self.hasil_faktor, items)
            w = self.f_status[kode]
            if not ada_hasil and st != "Ada":
                w.configure(text="", bg=tema.PANEL)
            elif st == "Ada":
                w.configure(text="ADA", fg="#7fd4a8", bg=tema.campur("#3fae78", tema.PANEL, 0.22))
            else:
                w.configure(text="TIDAK ADA", fg=tema.MUTED, bg=tema.FIELD)
            for k, _label in items:
                jml, nama = self.f_butir[k]
                names = self.hasil_faktor.get(k, [])
                jml.configure(text=f"{len(names)} Toko" if (names or ada_hasil) else "",
                              fg=tema.NILAI if names else tema.REDUP)
                if names:
                    # spasi tak-putus di dalam nama -> baris hanya patah di antara nama
                    nama.configure(text="   ·   ".join(n.replace(" ", " ") for n in names), fg=tema.FG)
                else:
                    nama.configure(text="Tidak ada dalam radius pencarian" if ada_hasil else "-", fg=tema.REDUP)
        if self.zona:
            self.l_rk_faktor.configure(text="  ·  ".join(
                f"{judul}: {faktor.status_grup(self.hasil_faktor, items)}" for _, judul, items in faktor.STRUKTUR))
        else:
            self.l_rk_faktor.configure(text="")

    def edit_faktor(self, k):
        """Jendela kecil untuk mengubah daftar nama satu butir (satu nama per baris, maksimal 6)."""
        d = tk.Toplevel(self)
        d.withdraw()
        d.title(f"Ubah {faktor.LABEL[k]}")
        d.configure(bg=tema.BG)
        d.transient(self)
        d.resizable(False, False)
        isi = tk.Frame(d, bg=tema.BG)
        isi.pack(padx=18, pady=14)
        tk.Label(isi, text=faktor.LABEL[k], bg=tema.BG, fg=tema.FG, font=tema.huruf(12, True)).pack(anchor="w")
        tk.Label(isi, text=f"Satu nama per baris, maksimal {faktor.MAKS_PER_BUTIR}. Kosongkan bila tidak ada.",
                 bg=tema.BG, fg=tema.MUTED, font=tema.huruf(8)).pack(anchor="w", pady=(2, 8))
        txt = tk.Text(isi, width=52, height=faktor.MAKS_PER_BUTIR + 1, bg=tema.FIELD, fg=tema.FG,
                      insertbackground=tema.FG, relief="flat", font=tema.huruf(10), padx=8, pady=6,
                      highlightthickness=1, highlightbackground=tema.GARIS, highlightcolor=tema.AKSEN)
        txt.pack()
        txt.insert("1.0", "\n".join(self.hasil_faktor.get(k, [])))
        txt.focus_set()

        def simpan(_e=None):
            nama = [s.strip(" ;\t") for s in txt.get("1.0", "end").splitlines() if s.strip(" ;\t")]
            self.hasil_faktor[k] = nama[:faktor.MAKS_PER_BUTIR]
            self.isi_faktor()
            d.destroy()
        bar = tk.Frame(isi, bg=tema.BG)
        bar.pack(fill="x", pady=(10, 0))
        tema.Tombol(bar, "Simpan", simpan, jenis="utama").pack(side="right")
        tema.Tombol(bar, "Batal", d.destroy).pack(side="right", padx=6)
        d.bind("<Escape>", lambda _e: d.destroy())
        d.bind("<Control-Return>", simpan)
        d.update_idletasks()
        d.geometry(f"+{self.winfo_rootx() + (self.winfo_width() - d.winfo_width()) // 2}"
                   f"+{self.winfo_rooty() + (self.winfo_height() - d.winfo_height()) // 3}")
        tema.bilah_gelap(d)
        d.deiconify()
        d.grab_set()

    # ================================================================ salin / ekspor
    def _data_titik(self):
        return {
            "alamat": self.e_alamat.get().strip(),
            "koordinat": f"{self.lat:.7f}, {self.lon:.7f}" if self.lat is not None else "",
            "prov": self.cb_prov.get(), "kab": self.cb_kab.get(), "kec": self.cb_kec.get(), "kel": self.cb_kel.get(),
            "radius": self.cb_radius.get(),
            "traffic": self.e_traffic.get().strip(), "speed": self.e_speed.get().strip(),
            "jalur": self.cb_jalur.get(), "separator": self.cb_sep.get(),
            "density_kec": angka(self.v_density.get()),
            "market_share": round(angka(self.v_density.get()) / PEMBAGI_MARKET_SHARE),
            "type_perumahan": self.v_type.get(),
        }

    def salin_titik(self):
        self.salin(salin.tsv(salin.baris_titik(self._data_titik(), self.v_satuan.get())), "Titik Lokasi & Kriteria")

    def _cek_zona(self):
        if not self.zona:
            messagebox.showinfo(APP, "Jalankan PROSES dulu di tab 1.")
            return False
        return True

    def _akses(self):
        return {z: self.cb_akses[z].get() for z in geo.ZONA}

    def salin_ringkas(self):
        if self._cek_zona():
            self.salin(salin.tsv(salin.baris_ringkas_zona(self.zona, self._akses(), self.v_satuan.get())),
                       "Ringkasan density")

    def salin_faktor(self):
        self.salin(salin.tsv(salin.baris_faktor(self.hasil_faktor, self.cb_kelas.get(), self.v_satuan.get())),
                   "Faktor Pendukung")

    def ekspor(self):
        if not self._cek_zona():
            return
        nama = "".join(ch for ch in (self.cb_kec.get() or "lokasi") if ch.isalnum() or ch in " -_").strip()
        awal = net.baca_pengaturan("folder_ekspor")
        if not awal or not os.path.isdir(awal):
            dok = os.path.join(os.path.expanduser("~"), "Documents")
            awal = dok if os.path.isdir(dok) else net.base_dir()
        path = filedialog.asksaveasfilename(
            parent=self, title="Simpan Excel", initialdir=awal,
            initialfile=f"Survei_{nama}_{datetime.datetime.now():%Y%m%d_%H%M}.xlsx",
            defaultextension=".xlsx", filetypes=[("Excel", "*.xlsx")])
        if not path:
            return
        path = os.path.normpath(path)
        try:
            salin.ekspor_excel(path, self._data_titik(), self.zona, self._akses(), self.hasil_faktor,
                               self.cb_kelas.get(), self.sumber)
        except PermissionError:
            messagebox.showerror(APP, "File Excel sedang terbuka atau folder tidak bisa ditulisi.\n"
                                      "Tutup filenya / pilih folder lain lalu coba lagi.")
            return
        except OSError as e:
            messagebox.showerror(APP, f"Gagal menyimpan Excel:\n{e}")
            return
        net.simpan_pengaturan("folder_ekspor", os.path.dirname(path))
        self.log(f"Excel tersimpan: {path}")
        self._ekspor_selesai(path)

    def _ekspor_selesai(self, path):
        """Jendela kecil setelah export: buka di Excel, tampilkan di folder, atau tutup."""
        d = tk.Toplevel(self)
        d.withdraw()
        d.title("Export selesai")
        d.configure(bg=tema.BG)
        d.transient(self)
        d.resizable(False, False)
        isi = tk.Frame(d, bg=tema.BG)
        isi.pack(padx=20, pady=16)
        tk.Label(isi, text="Excel berhasil disimpan", bg=tema.BG, fg=tema.FG,
                 font=tema.huruf(12, True)).pack(anchor="w")
        tk.Label(isi, text=os.path.basename(path), bg=tema.BG, fg=tema.FG, font=tema.huruf(10)).pack(
            anchor="w", pady=(6, 0))
        tk.Label(isi, text=os.path.dirname(path), bg=tema.BG, fg=tema.MUTED, font=tema.huruf(8),
                 wraplength=460, justify="left").pack(anchor="w", pady=(0, 12))

        def buka():
            d.destroy()
            try:
                os.startfile(path)
            except OSError as e:
                messagebox.showerror(APP, f"Tidak bisa membuka file:\n{e}")

        def folder():
            d.destroy()
            try:
                subprocess.Popen(f'explorer /select,"{path}"')
            except OSError:
                os.startfile(os.path.dirname(path))

        bar = tk.Frame(isi, bg=tema.BG)
        bar.pack(fill="x")
        tema.Tombol(bar, "Tutup", d.destroy).pack(side="right")
        tema.Tombol(bar, "Tampilkan di Folder", folder).pack(side="right", padx=6)
        tema.Tombol(bar, "Buka di Excel", buka, jenis="utama").pack(side="right")
        d.bind("<Escape>", lambda _e: d.destroy())
        d.bind("<Return>", lambda _e: buka())
        d.update_idletasks()
        d.geometry(f"+{self.winfo_rootx() + (self.winfo_width() - d.winfo_width()) // 2}"
                   f"+{self.winfo_rooty() + (self.winfo_height() - d.winfo_height()) // 3}")
        tema.bilah_gelap(d)
        d.deiconify()
        d.focus_set()
        d.grab_set()


def main():
    try:
        import ctypes
        ctypes.windll.shcore.SetProcessDpiAwareness(1)
        # identitas sendiri supaya taskbar memakai ikon aplikasi, bukan ikon Python
        ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("SurveiLokasiToko.App")
    except Exception:
        pass
    App().mainloop()


if __name__ == "__main__":
    main()
