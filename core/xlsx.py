"""Penulis file Excel (.xlsx) kecil tanpa library tambahan.

Pengganti openpyxl untuk Export Excel (supaya exe lebih kecil). Hanya fitur yang dipakai aplikasi:
teks & angka, huruf tebal/berwarna, isi warna, garis tipis, rata tengah, format angka,
gabung sel, lebar kolom. API meniru sebagian kecil openpyxl.
"""
import re
import zipfile
from xml.sax.saxutils import escape

_ILEGAL = re.compile(r"[\x00-\x08\x0b\x0c\x0e-\x1f]")


class Font:
    def __init__(self, bold=False, color=None):
        self.bold, self.color = bold, color

    def kunci(self):
        return (self.bold, self.color)


class PatternFill:
    def __init__(self, fill_type="solid", fgColor=None):
        self.fill_type, self.fgColor = fill_type, fgColor

    def kunci(self):
        return (self.fill_type, self.fgColor)


class Side:
    def __init__(self, style="thin", color="000000"):
        self.style, self.color = style, color


class Border:
    def __init__(self, left=None, right=None, top=None, bottom=None):
        self.left, self.right, self.top, self.bottom = left, right, top, bottom

    def kunci(self):
        return tuple((s.style, s.color) if s else None for s in (self.left, self.right, self.top, self.bottom))


class Alignment:
    def __init__(self, horizontal=None):
        self.horizontal = horizontal

    def kunci(self):
        return (self.horizontal,)


def huruf_kolom(c):
    s = ""
    while c:
        c, m = divmod(c - 1, 26)
        s = chr(65 + m) + s
    return s


def _nomor_kolom(huruf):
    n = 0
    for ch in huruf:
        n = n * 26 + ord(ch) - 64
    return n


class Cell:
    __slots__ = ("row", "column", "value", "font", "fill", "border", "alignment", "number_format")

    def __init__(self, row, column, value=None):
        self.row, self.column, self.value = row, column, value
        self.font = self.fill = self.border = self.alignment = None
        self.number_format = None

    @property
    def column_letter(self):
        return huruf_kolom(self.column)


class _Kolom:
    def __init__(self):
        self.width = None


class _Lebar(dict):
    def __missing__(self, huruf):
        k = self[huruf] = _Kolom()
        return k


class Worksheet:
    def __init__(self, title="Sheet1"):
        self.title = title
        self._sel = {}
        self._gabung = []
        self.column_dimensions = _Lebar()

    def cell(self, row, column, value=None):
        c = self._sel.get((row, column))
        if c is None:
            c = self._sel[(row, column)] = Cell(row, column)
        if value is not None:
            c.value = value
        return c

    def merge_cells(self, start_row, start_column, end_row, end_column):
        self._gabung.append(f"{huruf_kolom(start_column)}{start_row}:{huruf_kolom(end_column)}{end_row}")


def _xml_teks(v):
    return escape(_ILEGAL.sub("", str(v)), {'"': "&quot;"})


class Workbook:
    def __init__(self):
        self.active = Worksheet()

    def save(self, path):
        ws = self.active
        fonts = [Font().kunci()]
        fills = [("none", None), ("gray125", None)]     # 2 isi pertama wajib menurut format Excel
        borders = [(None, None, None, None)]
        fmts, xfs = {}, {}                                # format angka -> id, gaya -> nomor xf

        def idx(daftar, k):
            if k not in daftar:
                daftar.append(k)
            return daftar.index(k)

        def xf(c):
            k = (idx(fonts, c.font.kunci()) if c.font else 0,
                 idx(fills, c.fill.kunci()) if c.fill else 0,
                 idx(borders, c.border.kunci()) if c.border else 0,
                 fmts.setdefault(c.number_format, 164 + len(fmts)) if c.number_format else 0,
                 c.alignment.horizontal if c.alignment else None)
            if k == (0, 0, 0, 0, None):
                return 0
            return xfs.setdefault(k, len(xfs) + 1)

        # ---- isi lembar
        baris = {}
        for c in ws._sel.values():
            baris.setdefault(c.row, []).append(c)
        rows_xml = []
        for r in sorted(baris):
            sel = []
            for c in sorted(baris[r], key=lambda c: c.column):
                ref = f"{huruf_kolom(c.column)}{r}"
                s = xf(c)
                sa = f' s="{s}"' if s else ""
                v = c.value
                if v is None or v == "":
                    if s:
                        sel.append(f'<c r="{ref}"{sa}/>')
                elif isinstance(v, bool):
                    sel.append(f'<c r="{ref}"{sa} t="b"><v>{int(v)}</v></c>')
                elif isinstance(v, (int, float)):
                    sel.append(f'<c r="{ref}"{sa}><v>{v}</v></c>')
                else:
                    t = _xml_teks(v)
                    sp = ' xml:space="preserve"' if t != t.strip() else ""
                    sel.append(f'<c r="{ref}"{sa} t="inlineStr"><is><t{sp}>{t}</t></is></c>')
            if sel:
                rows_xml.append(f'<row r="{r}">{"".join(sel)}</row>')
        lebar = sorted(((_nomor_kolom(k), v.width) for k, v in ws.column_dimensions.items() if v.width))
        cols = ("<cols>" + "".join(f'<col min="{n}" max="{n}" width="{w}" customWidth="1"/>' for n, w in lebar)
                + "</cols>") if lebar else ""
        merge = (f'<mergeCells count="{len(ws._gabung)}">' + "".join(f'<mergeCell ref="{m}"/>' for m in ws._gabung)
                 + "</mergeCells>") if ws._gabung else ""
        sheet = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                 '<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" '
                 'xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">'
                 f'{cols}<sheetData>{"".join(rows_xml)}</sheetData>{merge}</worksheet>')

        # ---- gaya
        def warna(c):
            return f'<color rgb="FF{c}"/>' if c else ""
        font_xml = "".join(f'<font>{"<b/>" if b else ""}<sz val="11"/>{warna(c)}<name val="Calibri"/>'
                           f'<family val="2"/></font>' for b, c in fonts)
        fill_xml = "".join(
            f'<fill><patternFill patternType="{t}"/></fill>' if not c else
            f'<fill><patternFill patternType="{t}"><fgColor rgb="FF{c}"/><bgColor indexed="64"/></patternFill></fill>'
            for t, c in fills)

        def sisi(nama, s):
            return f"<{nama}/>" if not s else f'<{nama} style="{s[0]}"><color rgb="FF{s[1]}"/></{nama}>'
        border_xml = "".join("<border>" + "".join(sisi(n, s) for n, s in zip(("left", "right", "top", "bottom"), b))
                             + "<diagonal/></border>" for b in borders)
        fmt_xml = (f'<numFmts count="{len(fmts)}">' + "".join(
            f'<numFmt numFmtId="{i}" formatCode="{_xml_teks(k)}"/>' for k, i in fmts.items())
            + "</numFmts>") if fmts else ""
        xf_xml = ['<xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>']
        for (f, fl, b, n, a), _no in sorted(xfs.items(), key=lambda kv: kv[1]):
            atr = f'numFmtId="{n}" fontId="{f}" fillId="{fl}" borderId="{b}" xfId="0"'
            atr += (' applyNumberFormat="1"' if n else "") + (' applyFont="1"' if f else "") + \
                (' applyFill="1"' if fl else "") + (' applyBorder="1"' if b else "")
            xf_xml.append(f'<xf {atr} applyAlignment="1"><alignment horizontal="{a}"/></xf>' if a else f"<xf {atr}/>")
        styles = ('<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                  '<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">'
                  f'{fmt_xml}<fonts count="{len(fonts)}">{font_xml}</fonts>'
                  f'<fills count="{len(fills)}">{fill_xml}</fills>'
                  f'<borders count="{len(borders)}">{border_xml}</borders>'
                  '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
                  f'<cellXfs count="{len(xf_xml)}">{"".join(xf_xml)}</cellXfs>'
                  '<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles>'
                  '</styleSheet>')

        judul = _xml_teks(ws.title[:31])
        rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
        ct = "application/vnd.openxmlformats-officedocument.spreadsheetml"
        berkas = {
            "[Content_Types].xml":
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
                '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                '<Default Extension="xml" ContentType="application/xml"/>'
                f'<Override PartName="/xl/workbook.xml" ContentType="{ct}.sheet.main+xml"/>'
                f'<Override PartName="/xl/worksheets/sheet1.xml" ContentType="{ct}.worksheet+xml"/>'
                f'<Override PartName="/xl/styles.xml" ContentType="{ct}.styles+xml"/>'
                '<Override PartName="/docProps/core.xml" '
                'ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>'
                '</Types>',
            "_rels/.rels":
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                f'<Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/>'
                '<Relationship Id="rId2" '
                'Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" '
                'Target="docProps/core.xml"/>'
                '</Relationships>',
            "docProps/core.xml":
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" '
                'xmlns:dc="http://purl.org/dc/elements/1.1/">'
                f'<dc:title>{judul}</dc:title><dc:creator>Survei Lokasi Toko</dc:creator>'
                '</cp:coreProperties>',
            "xl/workbook.xml":
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                f'<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="{rel}">'
                f'<sheets><sheet name="{judul}" sheetId="1" r:id="rId1"/></sheets></workbook>',
            "xl/_rels/workbook.xml.rels":
                '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
                '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
                f'<Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/>'
                f'<Relationship Id="rId2" Type="{rel}/styles" Target="styles.xml"/>'
                '</Relationships>',
            "xl/worksheets/sheet1.xml": sheet,
            "xl/styles.xml": styles,
        }
        with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
            for nama, isi in berkas.items():
                z.writestr(nama, isi.encode("utf-8"))
