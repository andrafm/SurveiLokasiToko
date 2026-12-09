"""Tema gelap yang tenang + widget tombol bersudut bulat. Ubah warna/huruf cukup di sini."""
import tkinter as tk
import tkinter.font as tkfont
from tkinter import ttk

# ---------------------------------------------------------------- warna
BG = "#1c1f24"         # latar jendela
PANEL = "#24282f"      # kartu
FIELD = "#2c313a"      # isian, combobox
HEAD = "#2c313a"
HOVER = "#323843"      # latar saat disorot
GARIS = "#353b46"      # garis tepi kartu
GARIS_KUAT = "#4a5261" # garis tepi tombol / fokus
FG = "#e7eaef"         # teks utama
MUTED = "#8a93a0"      # label & keterangan
REDUP = "#5f6774"      # teks sangat redup
AKSEN = "#4c8dff"      # warna utama (tombol utama, angka hasil)
AKSEN_HOVER = "#669eff"
AKSEN_TEKAN = "#3a76e0"
NILAI = "#8fb8ff"      # angka hasil
PILIH = "#2f4a78"      # baris terpilih
LOG_BG = "#181a1f"
KARTU = PANEL

TTD = "#c9d3e0"        # warna dasar tanda pembuat (dicampur ke latar supaya samar)
F_TTD = ("Ink Free", "Segoe Script")   # huruf tanda pembuat (bawaan Windows 10/11), cadangan kedua


def campur(warna, latar, kuat):
    """Campur warna ke latar. kuat=0.45 -> terlihat seperti tulisan dengan opacity 45%."""
    a = [int(warna[i:i + 2], 16) for i in (1, 3, 5)]
    b = [int(latar[i:i + 2], 16) for i in (1, 3, 5)]
    return "#" + "".join(f"{round(y + (x - y) * kuat):02x}" for x, y in zip(a, b))


def bilah_gelap(win, warna=None):
    """Bilah judul jendela Windows ikut warna tema (Windows 11: warna persis; Windows 10: mode gelap)."""
    try:
        import ctypes
        win.update_idletasks()
        hwnd = ctypes.windll.user32.GetParent(win.winfo_id()) or win.winfo_id()
        dwm = ctypes.windll.dwmapi

        def atur(attr, nilai):
            v = ctypes.c_int(nilai)
            return dwm.DwmSetWindowAttribute(hwnd, attr, ctypes.byref(v), ctypes.sizeof(v))
        if atur(20, 1) != 0:          # DWMWA_USE_IMMERSIVE_DARK_MODE (Win10 20H1+ / Win11)
            atur(19, 1)               # nomor lama untuk Windows 10 versi awal
        w = (warna or BG).lstrip("#")
        r, g, b = int(w[0:2], 16), int(w[2:4], 16), int(w[4:6], 16)
        atur(35, b << 16 | g << 8 | r)                      # DWMWA_CAPTION_COLOR (Win11)
        t = FG.lstrip("#")
        atur(36, int(t[4:6], 16) << 16 | int(t[2:4], 16) << 8 | int(t[0:2], 16))   # warna teks judul
        atur(34, b << 16 | g << 8 | r)                      # DWMWA_BORDER_COLOR (Win11)
    except Exception:
        pass   # bukan Windows / versi lama: biarkan bilah bawaan


def huruf_ttd(root, ukuran):
    ada = set(tkfont.families(root))
    return (next((f for f in F_TTD if f in ada), F), ukuran, "bold")


# Warna zona: dipakai hanya sebagai garis tipis & titik, supaya tetap elegan
ZONA_WARNA = {"BARAT": "#e0a43c", "SELATAN": "#3fb6a8", "UTARA": "#5b9dff", "TIMUR": "#a685f0"}

# ---------------------------------------------------------------- huruf
F = "Segoe UI"
F_TEBAL = "Segoe UI Semibold"


def _pilih_font(root):
    global F, F_TEBAL
    ada = set(tkfont.families(root))
    if "Segoe UI Variable Text" in ada:
        F = "Segoe UI Variable Text"
    if "Segoe UI Variable Text Semibold" in ada:
        F_TEBAL = "Segoe UI Variable Text Semibold"
    elif "Segoe UI Semibold" not in ada:
        F_TEBAL = F


def huruf(ukuran=9, tebal=False):
    return (F_TEBAL if tebal else F, ukuran)


def pasang(root):
    _pilih_font(root)
    st = ttk.Style(root)
    st.theme_use("clam")
    f = huruf(9)
    st.configure(".", background=BG, foreground=FG, fieldbackground=FIELD, bordercolor=GARIS,
                 darkcolor=FIELD, lightcolor=FIELD, troughcolor=FIELD, selectbackground=PILIH,
                 selectforeground=FG, insertcolor=FG, font=f, focuscolor=AKSEN)
    st.configure("TFrame", background=BG)
    st.configure("TLabel", background=BG, foreground=FG)
    # Kartu
    st.configure("Kartu.TFrame", background=PANEL)
    st.configure("Kartu.TLabel", background=PANEL, foreground=FG)
    st.configure("KartuMuted.TLabel", background=PANEL, foreground=MUTED, font=huruf(8))
    st.configure("KartuLabel.TLabel", background=PANEL, foreground=MUTED)
    st.configure("KartuJudul.TLabel", background=PANEL, foreground=FG, font=huruf(10, True))
    st.configure("KartuNilai.TLabel", background=PANEL, foreground=NILAI, font=huruf(10, True))
    st.configure("KartuBesar.TLabel", background=PANEL, foreground=NILAI, font=huruf(13, True))
    st.configure("Kartu.TCheckbutton", background=PANEL, foreground=MUTED, indicatorbackground=FIELD,
                 indicatorforeground=FG)
    st.map("Kartu.TCheckbutton", background=[("active", PANEL)], indicatorbackground=[("selected", AKSEN)])
    st.configure("TCheckbutton", background=BG, foreground=MUTED, indicatorbackground=FIELD, indicatorforeground=FG)
    st.map("TCheckbutton", background=[("active", BG)], indicatorbackground=[("selected", AKSEN)])
    # Notebook: tab bawaan disembunyikan, diganti bar tab buatan sendiri
    st.configure("Polos.TNotebook", background=BG, borderwidth=0, tabmargins=0)
    st.layout("Polos.TNotebook.Tab", [])
    # Isian
    for w in ("TEntry", "TCombobox"):
        st.configure(w, fieldbackground=FIELD, foreground=FG, background=FIELD, arrowcolor=MUTED,
                     bordercolor=GARIS, lightcolor=FIELD, darkcolor=FIELD, insertcolor=FG, padding=(6, 3))
    st.map("TEntry", bordercolor=[("focus", AKSEN)], lightcolor=[("focus", FIELD)])
    st.map("TCombobox", fieldbackground=[("readonly", FIELD)], foreground=[("readonly", FG)],
           selectbackground=[("readonly", FIELD)], selectforeground=[("readonly", FG)],
           bordercolor=[("focus", AKSEN), ("hover", GARIS_KUAT)], arrowcolor=[("hover", FG)],
           background=[("hover", FIELD), ("pressed", FIELD)])
    st.configure("Angka.TEntry", font=huruf(10, True))
    # Tabel
    lh = tkfont.Font(root, font=huruf(9)).metrics("linespace")
    st.configure("Treeview", background=PANEL, fieldbackground=PANEL, foreground=FG, rowheight=lh + 5,
                 bordercolor=PANEL, borderwidth=0, lightcolor=PANEL, darkcolor=PANEL)
    st.layout("Treeview", [("Treeview.treearea", {"sticky": "nswe"})])
    st.map("Treeview", background=[("selected", PILIH)], foreground=[("selected", "#ffffff")])
    st.configure("Treeview.Heading", background=PANEL, foreground=MUTED, bordercolor=GARIS, relief="flat",
                 lightcolor=PANEL, darkcolor=PANEL, font=huruf(8, True), padding=(4, 3))
    st.map("Treeview.Heading", background=[("active", PANEL)], foreground=[("active", FG)])
    # Scrollbar & progress tipis
    st.configure("Vertical.TScrollbar", background=FIELD, troughcolor=PANEL, bordercolor=PANEL, arrowcolor=MUTED,
                 lightcolor=FIELD, darkcolor=FIELD, gripcount=0, arrowsize=10)
    st.configure("Tipis.Horizontal.TProgressbar", background=AKSEN, troughcolor=FIELD, bordercolor=BG,
                 lightcolor=AKSEN, darkcolor=AKSEN, thickness=4)
    st.configure("Muted.TLabel", foreground=MUTED, font=huruf(8))
    # Daftar pilihan combobox (widget tk biasa)
    root.option_add("*TCombobox*Listbox.background", FIELD)
    root.option_add("*TCombobox*Listbox.foreground", FG)
    root.option_add("*TCombobox*Listbox.selectBackground", AKSEN)
    root.option_add("*TCombobox*Listbox.selectForeground", "#ffffff")
    root.option_add("*TCombobox*Listbox.font", huruf(9))
    root.option_add("*TCombobox*Listbox.relief", "flat")
    root.option_add("*Menu.font", huruf(9))
    root.configure(bg=BG)


def latar(w):
    """Warna latar sebuah widget (tk atau ttk)."""
    try:
        return w.cget("bg")
    except tk.TclError:
        st = ttk.Style(w)
        gaya = w.cget("style") or w.winfo_class()
        return st.lookup(gaya, "background") or BG


def kartu(parent, judul=None, kanan=None, garis_warna=None, pad=(10, 8)):
    """Kartu: bingkai tipis + judul. Mengembalikan (kartu, isi). kanan: fungsi(frame) untuk tombol di kanan judul."""
    luar = tk.Frame(parent, bg=PANEL, highlightthickness=1, highlightbackground=GARIS, highlightcolor=GARIS)
    if garis_warna:
        tk.Frame(luar, bg=garis_warna, height=3).pack(fill="x")
    if judul or kanan:
        h = tk.Frame(luar, bg=PANEL)
        h.pack(fill="x", padx=pad[0], pady=(pad[1], 0))
        if judul:
            tk.Label(h, text=judul, bg=PANEL, fg=FG, font=huruf(10, True)).pack(side="left")
        if kanan:
            kanan(h)
    isi = ttk.Frame(luar, style="Kartu.TFrame", padding=(pad[0], 6, pad[0], pad[1]))
    isi.pack(fill="both", expand=True)
    return luar, isi


class Tombol(tk.Canvas):
    """Tombol datar bersudut bulat dengan efek sorot.

    jenis: "utama" (biru solid), "garis" (bingkai tipis), "teks" (tanpa bingkai).
    Mendukung configure(text=..., state=...) seperti tombol biasa.
    """

    def __init__(self, master, text="", command=None, jenis="garis", ukuran=9, tebal=None, padx=12, pady=4,
                 warna=None, lebar=None, radius=5):
        self._bg = latar(master)
        super().__init__(master, highlightthickness=0, bd=0, bg=self._bg, cursor="hand2")
        self.jenis, self.command, self.radius = jenis, command, radius
        self.font = tkfont.Font(self, font=huruf(ukuran, jenis == "utama" if tebal is None else tebal))
        self.padx, self.pady, self.lebar = padx, pady, lebar
        self.warna = warna
        self._text, self._state, self._hover, self._tekan = text, "normal", False, False
        self.bind("<Enter>", lambda _e: self._set(hover=True))
        self.bind("<Leave>", lambda _e: self._set(hover=False, tekan=False))
        self.bind("<ButtonPress-1>", lambda _e: self._set(tekan=True))
        self.bind("<ButtonRelease-1>", self._lepas)
        self._ukur()
        self.bind("<Configure>", lambda _e: self._gambar())

    def _ukur(self):
        w = self.lebar or self.font.measure(self._text) + 2 * self.padx
        h = self.font.metrics("linespace") + 2 * self.pady
        super().configure(width=w, height=h)
        self._gambar()

    def _warna(self):
        mati = self._state == "disabled"
        if self.jenis == "utama":
            isi = FIELD if mati else (AKSEN_TEKAN if self._tekan else AKSEN_HOVER if self._hover else (self.warna or AKSEN))
            return isi, isi, (REDUP if mati else "#ffffff")
        if self.jenis == "teks":
            isi = HOVER if (self._hover and not mati) else self._bg
            return isi, isi, (REDUP if mati else (self.warna or MUTED) if not self._hover else FG)
        isi = HOVER if (self._hover and not mati) else self._bg
        tepi = (self.warna or GARIS_KUAT) if (self._hover and not mati) else GARIS_KUAT
        return isi, tepi, (REDUP if mati else FG)

    def _gambar(self):
        self.delete("all")
        w, h = int(self.cget("width")), int(self.cget("height"))
        if self.winfo_width() > 1:
            w, h = self.winfo_width(), self.winfo_height()
        isi, tepi, teks = self._warna()
        r = min(self.radius, h // 2)
        x1, y1, x2, y2 = 0, 0, w - 1, h - 1
        pts = [x1 + r, y1, x2 - r, y1, x2, y1, x2, y1 + r, x2, y2 - r, x2, y2, x2 - r, y2, x1 + r, y2,
               x1, y2, x1, y2 - r, x1, y1 + r, x1, y1]
        self.create_polygon(pts, smooth=True, fill=isi, outline=tepi)
        self.create_text(w / 2, h / 2, text=self._text, fill=teks, font=self.font)

    def _set(self, hover=None, tekan=None):
        if hover is not None:
            self._hover = hover
        if tekan is not None:
            self._tekan = tekan
        self._gambar()

    def _lepas(self, e):
        aktif = self._tekan and 0 <= e.x < self.winfo_width() and 0 <= e.y < self.winfo_height()
        self._set(tekan=False)
        if aktif and self._state != "disabled" and self.command:
            self.command()

    def configure(self, cnf=None, **kw):
        ubah = False
        if "text" in kw:
            self._text = kw.pop("text")
            ubah = True
        if "state" in kw:
            self._state = str(kw.pop("state"))
            super().configure(cursor="arrow" if self._state == "disabled" else "hand2")
            self._gambar()
        if "command" in kw:
            self.command = kw.pop("command")
        if cnf or kw:
            super().configure(cnf, **kw)
        if ubah:
            self._ukur()

    config = configure

    def cget(self, key):
        if key == "text":
            return self._text
        if key == "state":
            return self._state
        return super().cget(key)

    def invoke(self):
        if self._state != "disabled" and self.command:
            self.command()


class BarTab(tk.Frame):
    """Bar tab datar dengan garis bawah biru pada tab aktif. Mengendalikan ttk.Notebook bertab tersembunyi."""

    def __init__(self, master, notebook):
        super().__init__(master, bg=BG)
        self.nb, self.item = notebook, []
        notebook.bind("<<NotebookTabChanged>>", lambda _e: self._segarkan(), add="+")

    def tambah(self, tab, judul):
        f = tk.Frame(self, bg=BG, cursor="hand2")
        f.pack(side="left", padx=(0, 18))
        lb = tk.Label(f, text=judul, bg=BG, fg=MUTED, font=huruf(10, True), cursor="hand2")
        lb.pack(pady=(4, 5))
        gr = tk.Frame(f, bg=BG, height=2)
        gr.pack(fill="x")
        for w in (f, lb):
            w.bind("<Button-1>", lambda _e, t=tab: self.nb.select(t))
            w.bind("<Enter>", lambda _e, l=lb, t=tab: l.configure(fg=FG))
            w.bind("<Leave>", lambda _e: self._segarkan())
        self.item.append((tab, lb, gr))
        self._segarkan()

    def _segarkan(self):
        try:
            aktif = self.nb.select()
        except tk.TclError:
            return
        for tab, lb, gr in self.item:
            on = str(tab) == aktif
            lb.configure(fg=FG if on else MUTED)
            gr.configure(bg=AKSEN if on else BG)
