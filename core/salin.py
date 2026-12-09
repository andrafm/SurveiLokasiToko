"""Format teks untuk disalin ke Excel (dipisah TAB = pindah sel) dan ekspor .xlsx."""
from . import faktor as fk
from . import geo

MAX_NAMA = 6  # nama toko per baris faktor pendukung (terdekat dulu)


def _fmt(n):
    return f"{int(n):,}".replace(",", ".")


def _nilai(n, satuan, pakai):
    return f"{_fmt(n)} {satuan}" if pakai else str(int(n))


def tsv(rows):
    return "\n".join("\t".join("" if c is None else str(c) for c in r) for r in rows)


def baris_zona(z, pakai_satuan=False):
    """Kiri: nama jalan, kanan: unit."""
    return [(nm, _nilai(u, "Unit", pakai_satuan)) for nm, u in z["rows"]]


def baris_ringkas_zona(zona, akses, pakai_satuan=False):
    out = []
    for z in geo.ZONA:
        d = zona[z]
        out.append((f"ZONA {z}", ""))
        out.append(("DENSITY :", _nilai(d["density"], "Unit", pakai_satuan)))
        out.append(("AKSES SARANA TRANSPORTASI :", akses.get(z, "MUDAH")))
        out.append(("MARKET DENSITY :", _nilai(d["market"], "Unit", pakai_satuan)))
    total = sum(zona[z]["market"] for z in geo.ZONA)
    out.append(("TOTAL MARKET DENSITY :", _nilai(total, "Unit", pakai_satuan)))
    return out


def baris_faktor(hasil, kelas_jalan, pakai_satuan=False):
    out = [("VII. FAKTOR/MARKET PENDUKUNG (Radius 500m)",),
           ("VII.I Kelas Jalan", kelas_jalan)]
    for kode, judul, items in fk.STRUKTUR:
        out.append((f"{kode} {judul}", fk.status_grup(hasil, items)))
        for k, label in items:
            names = hasil.get(k, [])
            out.append((label, _nilai(len(names), "Toko", pakai_satuan), "Nama Toko :", *names[:MAX_NAMA]))
    return out


def baris_titik(d, pakai_satuan=False):
    sep = d["separator"]
    separator = "Ada" if sep.startswith("Ada") or sep == "Tidak ada U-Turn" else "Tidak ada"
    uturn = "Ada" if sep == "Ada + U-Turn" else "Tidak ada"
    return [
        ("1. TITIK LOKASI", ""),
        ("Alamat", d["alamat"]),
        ("Koordinat", d["koordinat"]),
        ("Provinsi", d["prov"]), ("Kota/Kabupaten", d["kab"]),
        ("Kecamatan", d["kec"]), ("Kelurahan/Desa", d["kel"]),
        ("Radius Density", d["radius"]),
        ("", ""),
        ("V.I Kriteria Jalan", ""),
        ("a. Traffic Motor (5 menit)", f"{d['traffic']} Motor" if pakai_satuan else d["traffic"]),
        ("b. Speed Motor", f"{d['speed']} KM/Jam" if pakai_satuan else d["speed"]),
        ("c. Jalur depan toko", d["jalur"]),
        ("d. Separator Jalan", separator),
        ("e. U-Turn", uturn),
        ("", ""),
        ("Kriteria Penduduk", ""),
        ("a. Density per Kecamatan", _nilai(d["density_kec"], "Penduduk", pakai_satuan)),
        ("b. Market Share", _nilai(d["market_share"], "Ban Per Bulan", pakai_satuan)),
        ("c. Type Perumahan", d["type_perumahan"]),
    ]


def ekspor_excel(path, titik, zona, akses, hasil_faktor, kelas_jalan, sumber_info):
    from .xlsx import Alignment, Border, Font, PatternFill, Side, Workbook   # tanpa openpyxl (exe lebih kecil)

    wb = Workbook()
    ws = wb.active
    ws.title = "Survei Lokasi"
    tebal = Font(bold=True)
    biru = Font(bold=True, color="1F3FBF")
    kuning = PatternFill("solid", fgColor="FFFF00")
    garis = Side(style="thin", color="999999")
    kotak = Border(left=garis, right=garis, top=garis, bottom=garis)

    r = 1
    for row in baris_titik(titik, True):
        ws.cell(r, 2, row[0]).font = tebal if row[0] and row[0][:2] not in ("a.", "b.", "c.", "d.", "e.") else Font()
        ws.cell(r, 3, row[1]).font = biru
        r += 1
    r += 1
    ws.cell(r, 2, f"2. DENSITY/KEPADATAN PENDUDUK (Radius {titik['radius']})").font = tebal
    r += 1
    col = 1
    top = r
    for z in geo.ZONA:
        d = zona[z]
        c = ws.cell(top, col, f"ZONA {z}")
        c.font, c.fill, c.alignment = tebal, kuning, Alignment(horizontal="center")
        ws.merge_cells(start_row=top, start_column=col, end_row=top, end_column=col + 2)
        for i, h in enumerate(("No.", "Nama Jalan/Gang", "Jumlah Hunian")):
            ws.cell(top + 1, col + i, h).font = tebal
        for i in range(25):
            rr = top + 2 + i
            ws.cell(rr, col, f"{i + 1}.")
            if i < len(d["rows"]):
                ws.cell(rr, col + 1, d["rows"][i][0])
                cu = ws.cell(rr, col + 2, d["rows"][i][1])
                cu.number_format = '#,##0" Unit"'
                cu.font = Font(color="1F3FBF")
            for k in range(3):
                ws.cell(rr, col + k).border = kotak
        base = top + 27
        for j, (lab, val) in enumerate((("DENSITY :", d["density"]), ("AKSES SARANA TRANSPORTASI :", akses.get(z, "MUDAH")),
                                        ("MARKET DENSITY :", d["market"]))):
            ws.cell(base + j, col, lab).font = tebal
            cv = ws.cell(base + j, col + 2, val)
            cv.font = biru
            if isinstance(val, int):
                cv.number_format = '#,##0" Unit"'
        ws.column_dimensions[ws.cell(1, col).column_letter].width = 5
        ws.column_dimensions[ws.cell(1, col + 1).column_letter].width = 30
        ws.column_dimensions[ws.cell(1, col + 2).column_letter].width = 15
        col += 4
    r = top + 31
    ws.cell(r, 2, "TOTAL MARKET DENSITY :").font = tebal
    ct = ws.cell(r, 3, sum(zona[z]["market"] for z in geo.ZONA))
    ct.font, ct.number_format = biru, '#,##0" Unit"'
    r += 2
    for row in baris_faktor(hasil_faktor, kelas_jalan, True):
        for i, v in enumerate(row):
            c = ws.cell(r, 2 + i, v)
            if i == 0 and (v.startswith("VII")):
                c.font = tebal
            elif i == 1:
                c.font = biru
        r += 1
    r += 1
    ws.cell(r, 2, "Sumber data:").font = tebal
    for s in sumber_info:
        r += 1
        ws.cell(r, 2, s)
    wb.save(path)
