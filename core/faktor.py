"""Klasifikasi tempat usaha sekitar toko menjadi butir FAKTOR/MARKET PENDUKUNG.

Aturan (keputusan pengguna):
- Bengkel tradisional: bengkel MOTOR saja, bukan bengkel mobil.
- Bengkel resmi: AHASS / Yamaha / Suzuki / Kawasaki dll. dengan nama lengkap.
- Aksesoris: toko sparepart / variasi motor (lampu, biled, velg...). Bukan helm, knalpot, jok, las, cat, dll.
- SPBU: Pertamina saja, "SPBU Pertamina <nomor> <tempat>". Bukan pertashop / pertamini / eceran.
- Minimarket: dengan nama cabang ("Alfamart Bugis Malang").
- Bank: bank besar (BRI, BNI, BCA, Mandiri, Bank Jatim, ...). Bukan BPR / koperasi / agen / ATM.
- Pemerintahan: kantor desa/kelurahan/kecamatan + kantor pemerintah lain (pajak, polisi, TNI, ...).
- Sekolah: SD, SMP, SMA/SMK, pondok pesantren, universitas. Bukan TK/PAUD/bimbel/kursus.
- Perkantoran: ekspedisi + gedung/kantor yang menarik konsumen. Bukan koperasi / konter HP.
Tiap butir 0-6 nama, tidak dipaksa terisi.
"""
import re
from difflib import SequenceMatcher

from . import esri, geo

# (kode, judul grup, [(kunci, label formulir)]) -> kode & label formulir dipakai saat salin / Excel
STRUKTUR = [
    ("VII.II", "Pusat Otomotif", [("bengkel_trad", "a. Bengkel Tradisional"), ("bengkel_resmi", "b. Bengkel Resmi"),
                                   ("aksesoris", "c. Toko aksesoris motor"), ("spbu", "d. SPBU")]),
    ("VII.III", "Kawasan PaGu", [("pabrik", "a. Pabrik"), ("gudang", "b. Gudang")]),
    ("VII.IV", "Keramaian Niaga", [("minimarket", "a. Minimarket"), ("bank", "b. Bank"),
                                    ("pemerintahan", "c. Pusat Pemerintahan"),
                                    ("sekolah", "d. Universitas/Sekolah SMA"), ("perkantoran", "e. Perkantoran")]),
]
# label tampilan di aplikasi (tanpa a/b/c)
LABEL = {"bengkel_trad": "Bengkel Tradisional", "bengkel_resmi": "Bengkel Resmi", "aksesoris": "Toko Aksesoris Motor",
         "spbu": "SPBU", "pabrik": "Pabrik", "gudang": "Gudang", "minimarket": "Minimarket", "bank": "Bank",
         "pemerintahan": "Pusat Pemerintahan", "sekolah": "Sekolah / Universitas", "perkantoran": "Perkantoran"}

MAKS_PER_BUTIR = 6

R = lambda p: re.compile(p, re.I)

# ---------------------------------------------------------------- otomotif
MOBIL = R(r"(mobil|\bcars?\b|\bauto\b|autos\b|garage|garasi|4x4|off ?road|truk|truck|diesel|spooring|balancing|"
          r"power ?steer|kaki[ -]?kaki|\bac\b|radiator|electrical|elektrik|\bcat\b|duco|dempul|body repair|"
          r"karoseri|pick ?up|toyota|daihatsu|mitsubishi|nissan|wuling|hyundai|isuzu|hino|chery|mazda|\bkia\b|"
          r"\bbmw\b|mercedes)")
BUKAN_OTO = R(r"(\blas\b|helm|knalpot|\bjok\b|jok\w*|stiker|sticker|decal|kaca film|cuci|salon|wash|doorsmeer|"
              r"tambal|nitrogen|rental|sewa|parkir|cover|jas hujan|sablon|bordir|aki\b|accu|\bban\b|tire|tyre)")
MERK_MOTOR = R(r"\b(ahass|yamaha|suzuki|kawasaki|tvs|vespa|piaggio|benelli|royal enfield|ktm|mpm|"
               r"sun ?star|sinar ?terang|astra motor|honda|viar|gesits|polytron|selis|united|"
               r"nusantara sakti|mitra pinasthika|\bahm\b)\b")
BENGKEL_RESMI_KATA = R(r"(ahass|dealer|sorum|showroom|resmi|flagship|yss|authorized|\bmpm\b|astra motor|"
                       r"sun ?star|sinar ?terang)")
AKSESORIS = R(r"(aksesor|asesor|accessor|variasi|spare ?part|sparepart|onderdil|suku cadang|velg|lampu|biled|"
              r"bi-?led|\bled\b|projie|racing|parts?\b|modif)")
BENGKEL_MOTOR = R(r"(bengkel|servis|service|motor|\bmtr\b|speed|tune ?up|injeksi)")

# ---------------------------------------------------------------- SPBU
SPBU_BUKAN = R(r"(pertashop|pertamini|pom mini|mini|eceran|kios|bensin bu|shell|vivo|\bbp\b|akr|mobil indostation|"
               r"nitrogen|elpiji|lpg|gas elpiji|agen|pangkalan|spbe|spbg|bbg|tol)")
NO_SPBU = re.compile(r"(\d{2})\.?\s?(\d{3})\.?\s?(\d{2,3})\b")

# ---------------------------------------------------------------- niaga
MINIMARKET = R(r"\b(alfamart|alfamidi|alfa midi|alfa express|indomaret|indomart|indomaret point|lawson|circle ?k|"
               r"family ?mart|superindo|super indo|yomart|ya mart|sakinah|basmalah|minimarket|mini market|"
               r"swalayan|toserba|supermarket)\b")
MEREK_MINI = [("alfamidi", "Alfamidi"), ("alfa midi", "Alfamidi"), ("alfamart", "Alfamart"), ("alfa express", "Alfa Express"),
              ("indomaret point", "Indomaret Point"), ("indomaret", "Indomaret"), ("indomart", "Indomaret"),
              ("lawson", "Lawson"), ("circle k", "Circle K"), ("circlek", "Circle K"), ("family mart", "FamilyMart"),
              ("familymart", "FamilyMart"), ("superindo", "Superindo"), ("super indo", "Superindo"),
              ("yomart", "Yomart"), ("basmalah", "Basmalah"), ("sakinah", "Sakinah")]
BANK_BESAR = R(r"(\bbank\b.*\b(rakyat|negara|central|mandiri|tabungan|syariah|jatim|jateng|jabar|bjb|dki|bpd|danamon|"
               r"cimb|permata|ocbc|maybank|panin|mega|muamalat|btpn|sinarmas|uob|bukopin|kb|nobu|nusantara|"
               r"jawa timur|jawa tengah|sumut|nagari|kalbar|kalsel|kaltim|sulsel|ntb|bali|papua|aceh|riau|"
               r"sumsel|lampung|bengkulu|jambi|banten|diy|bpd)|"
               r"\b(bri|bni|bca|btn|bsi|bjb|bpd)\b|bank jatim|mandiri (kc|kcp|cabang|syariah)|^mandiri$|"
               r"danamon|cimb|permata|ocbc|maybank|panin bank|muamalat|btpn)")
BANK_BUKAN = R(r"(bpr|\bbprs\b|perkreditan|koperasi|\bkop\b|kopera|\bksp\b|\bkud\b|\bbmt\b|cooperative|gadai|"
               r"pegadaian|\batm\b|brilink|bri link|agen|laku ?pandai|link\b|finance|leasing|asuransi|"
               r"western union|money changer|valas|sampah|\bcrm\b|\bcdm\b|setor tunai|tarik tunai|\bbumdes\b|bank sampah|mandiri utama|citra mandiri)")

# (pola, nama singkat) untuk menamai cabang bank & membuang duplikat
MEREK_BANK = [(r"\b(bri|bank rakyat)", "BRI"), (r"\b(bni|bank negara)", "BNI"), (r"\b(bca|bank central)", "BCA"),
              (r"\b(bsi|bank syariah indonesia)", "BSI"), (r"\bmandiri\b", "Bank Mandiri"),
              (r"\b(btn|bank tabungan negara)", "BTN"), (r"(bank jatim|bpd jatim|bank jawa timur)", "Bank Jatim"),
              (r"(bank jateng|bank jawa tengah)", "Bank Jateng"), (r"\bbjb\b", "Bank BJB"), (r"danamon", "Danamon"),
              (r"cimb", "CIMB Niaga"), (r"permata", "Bank Permata"), (r"ocbc", "OCBC"), (r"maybank", "Maybank"),
              (r"panin", "Panin Bank"), (r"\bmega\b", "Bank Mega"), (r"muamalat", "Bank Muamalat"), (r"btpn", "BTPN")]
MEREK_BANK_HAPUS = [r"\bbank\b", r"\bpt\b", r"\b(persero|tbk|indonesia|rakyat|negara|central|asia|syariah|tabungan|"
                    r"jawa timur|jatim|jateng|jawa tengah|bjb|bri|bni|bca|bsi|btn|mandiri|danamon|cimb|niaga|"
                    r"permata|ocbc|nisp|maybank|panin|mega|muamalat|btpn|cabang|kantor|unit|kc|kcp)\b", r"[().,\-]"]
SINGKATAN_SEKOLAH = [(r"^sman\b\.?", "SMA Negeri"), (r"^smkn\b\.?", "SMK Negeri"), (r"^smpn\b\.?", "SMP Negeri"),
                     (r"^sdn\b\.?", "SD Negeri"), (r"^man\b", "MA Negeri"), (r"^mtsn\b", "MTs Negeri"),
                     (r"^min\b", "MI Negeri"), (r"^pp\.?\s", "Pondok Pesantren ")]
INGGRIS = [(r"^kantor lurah\b", "Kantor Kelurahan"), (r"^kantor camat\b", "Kantor Kecamatan"),
           (r"^kantor kades\b", "Kantor Desa"),
           (r"^village office\b", "Kantor Desa"), (r"^district office\b", "Kantor Kecamatan"),
           (r"^sub-?district office\b", "Kantor Kecamatan"), (r"^police station\b", "Polsek"),
           (r"^post office\b", "Kantor Pos")]
PEMERINTAH = R(r"(kantor (desa|kelurahan|lurah|kecamatan|camat|kepala desa|bupati|wali ?kota|dprd|dinas|pajak|"
               r"pelayanan pajak|samsat|urusan agama|imigrasi|pertanahan|kementerian|kemenag|badan|bpn|"
               r"kejaksaan|pengadilan|cabang dinas|uptd?|pengamat)|balai (desa|kelurahan|kota|besar)|"
               r"^(desa|kelurahan|kecamatan) [a-z]|pemerintah|pemkab|pemkot|pendopo|"
               r"\b(polsek|polres|polresta|polrestabes|polda|polisi|satlantas|sat lantas|brimob|"
               r"koramil|kodim|kodam|korem|lanud|yonif|denpom|kipan|"
               r"kua|kpp|kp2kp|samsat|bapenda|dispenda|bpkad|dispendukcapil|dukcapil|bpjs|bps|bpbd|"
               r"puskesmas|rsud|pengadilan|kejari|kejaksaan|imigrasi|bpn|kemenag|upt|uptd|dinas|"
               r"dprd|kpu|bawaslu|panwascam|damkar|pemadam)\b|village office|district office|police)")
PEMERINTAH_BUKAN = R(r"(balai (rw|rt|warga|dusun|pertemuan)|\b(rw|rt)\b|halte|tour|travel|residence|perum|perumahan|cluster|notaris|\bcv\b|\bpt\b|toko|warung|kost|"
                     r"\beks\b|eks\.|sumber|mata air|rumah|pos ronda|pos kamling|\bmakam\b|tpu|lapangan|masjid|"
                     r"mushol|gereja|parkir|wisata|catering|koperasi|kantin)")

SEKOLAH_KUAT = (r"universitas|institut|sekolah tinggi|politeknik|poltek|akademi|\bstai\b|\bstit\b|\bstie\b|"
                r"\bstikes\b|\bstkip\b|\buin\b|\bsma[nk]?\b|\bsmk[n]?\b|\bslta\b|madrasah|\bsmp[n]?\b|\bsltp\b|"
                r"\bmts[n]?\b|\bsd[n]?\b|\bsdi\b|\bsdit\b|sd negeri|pondok|ponpes|pesantren|sekolah dasar|"
                r"sekolah menengah|\bpp\.? [a-z]")
SEKOLAH_KUAT_RE = R(SEKOLAH_KUAT)
SEKOLAH = R(SEKOLAH_KUAT + r"|\b(man|ma|mas|mi|min|mis|pp)(?=\s|$)")
SEKOLAH_BUKAN = R(r"(\btk\b|\btka\b|\bra\b|raudhatul|taman kanak|paud|kelompok bermain|\bkb\b|playgroup|daycare|"
                  r"bimbel|bimbingan|kursus|\bles\b|privat|lpk|lembaga|primagama|ganesha|neutron|sony sugema|"
                  r"tpq|tpa\b|\bmadin\b|diniyah|asrama|sekertariat|sekretariat|kantin|koperasi|toko|alumni|"
                  r"seragam|fotocopy|foto ?copy|komite|dinas pendidikan)")

EKSPEDISI = R(r"(\bjne\b|j&t|j & t|\bjnt\b|sicepat|si cepat|anteraja|ninja ?x?press|ninja express|lion parcel|"
              r"id express|sap express|wahana|\btiki\b|pos indonesia|kantor pos|shopee express|spx|jtr|"
              r"indah cargo|dakota|deliveree|lazada express|\blex\b|paxel|rpx|ekspedisi|expedisi|cargo|kargo)")
KANTOR = R(r"(gedung|tower|menara|graha|wisma|plaza|office|kantor|\bpt\b|perusahaan|\bpln\b|ulp|telkom|"
           r"pdam|perumda|bpjs|pegadaian|\bfif\b|fifgroup|adira|\bbaf\b|\bwom\b|mega finance|mtf|summit|"
           r"oto (multiartha|kredit)|mandiri utama|finance|leasing|asuransi|notaris|bpr\b|perkreditan|"
           r"\bcv\b|developer|properti|marketing office)")
KANTOR_BUKAN = R(r"(koperasi|\bkop\b|\bksp\b|\bkud\b|\bbmt\b|cooperative|cell\b|cellular|seluler|ponsel|phone|"
                 r"pulsa|konter|counter|\bhp\b|gadget|fotocopy|foto ?copy|laundry|salon|kost|warung|toko|"
                 r"sumber|mata air|masjid|mushol|rumah makan|cafe|kafe|ekspedisi pribadi)")

PABRIK = R(r"(pabrik|industri|factory|\bpt\b.*(manufaktur|plastik|kayu|tembakau|gula|pakan|tekstil|garmen)|"
           r"penggilingan|selep|tobacco|rokok|konveksi)")
GUDANG = R(r"(gudang|warehouse|depo\b|distributor|distribution center|\bdc\b)")


def _norm(nm):
    return re.sub(r"[^a-z0-9]", "", nm.lower())


def _rapikan(nm):
    nm = re.sub(r"\s+", " ", nm).strip(" -,.")
    if nm.isupper() or nm.islower():
        kecil = {"dan", "di", "ke"}
        nm = " ".join(w if (w.isupper() and len(w) <= 4) else (w.lower() if w.lower() in kecil else w.capitalize())
                      for w in nm.split())
    return nm


def _inti_jalan(jl):
    """'Jalan Raya Bugis No 3' -> 'Bugis'; gang / kosong -> ''."""
    jl = re.sub(r"^(jalan|jln\.?|jl\.?)\s+", "", (jl or "").strip(), flags=re.I)
    jl = re.sub(r"^(raya|ry\.?)\s+", "", jl, flags=re.I)
    jl = re.sub(r"\b(no\.?|nomor|gang|gg\.?|rt|rw)\b.*$", "", jl, flags=re.I).strip(" ,.-")
    jl = re.sub(r"\s+\d+[a-z]?$", "", jl, flags=re.I)
    if not jl or re.search(r"(tol|lingkungan|tanpa nama|unnamed)", jl, re.I) or len(jl) > 28:
        return ""
    return jl


def _kota(k):
    return re.sub(r"^(kabupaten|kab\.?|kota)\s+", "", (k or "").strip(), flags=re.I)


def _alamat(p):
    """Jalan/desa/kota tempat: dari data Esri, kalau kosong dari reverse geocode."""
    if p.get("desa") or p.get("jalan"):
        return p
    tags = p.get("tags") or {}
    if tags.get("addr:street") or tags.get("addr:village"):
        return {"jalan": tags.get("addr:street", ""), "desa": tags.get("addr:village") or tags.get("addr:suburb", ""),
                "kota": tags.get("addr:city", "")}
    return esri.alamat(p["lat"], p["lon"])


def _ada(teks, kata):
    return _norm(kata) in _norm(teks)


# ---------------------------------------------------------------- nama per kategori
def _nama_spbu(p):
    nm = p["name"]
    m = NO_SPBU.search(nm) or NO_SPBU.search((p.get("tags") or {}).get("ref", ""))
    nomor = f"{m.group(1)}.{m.group(2)}.{m.group(3)}" if m else ""
    sisa = nm[m.end():] if m and NO_SPBU.search(nm) else nm
    a = _alamat(p)
    kota = _kota(a.get("kota"))
    tempat = re.sub(r"(?i)\b(spbu|pertamina|gas station|coco|codo|dodo|tac|pt|persero|patra niaga)\b", "", sisa)
    if kota:
        tempat = re.sub(rf"(?i)\b{re.escape(kota)}\b", "", tempat)
    tempat = re.sub(r"\s+", " ", tempat).strip(" -,.()")
    if len(tempat) < 3:
        tempat = a.get("desa") or _inti_jalan(a.get("jalan")) or kota
    return _rapikan(" ".join(x for x in ("SPBU Pertamina", nomor, tempat) if x)), nomor


def _nama_cabang(p, merek, hapus=None):
    """'Alfamart' -> 'Alfamart Bugis Malang'. Nama yang sudah memuat cabang dibiarkan."""
    nm = _rapikan(p["name"])
    sisa = re.sub(r"(?i)\b(minimarket|mini market|toko|store)\b", "", nm)
    for pola in (hapus or [re.escape(k) for k, _ in MEREK_MINI]):
        sisa = re.sub(pola, "", sisa, flags=re.I)
    if len(re.sub(r"[^a-z]", "", sisa.lower())) >= 3:
        return nm if not nm.islower() else nm.title()
    a = _alamat(p)
    lok = _inti_jalan(a.get("jalan")) or a.get("desa") or ""
    kota = _kota(a.get("kota"))
    bag = [merek, lok]
    if kota and not _ada(lok, kota):
        bag.append(kota)
    return _rapikan(" ".join(b for b in bag if b))


GENERIK = R(r"^(kantor pos|pos indonesia|jne|j&t|jnt|j&t express|sicepat|anteraja|ninja xpress|lion parcel|"
            r"id express|tiki|pegadaian|fif|adira|pln|telkom|puskesmas|polsek|koramil|kua|samsat|"
            r"kantor desa|balai desa|kantor kelurahan|kantor kecamatan)(\s*\d*)?$")


def _nama_resmi(p):
    nm = _rapikan(p["name"])
    if len(nm.split()) >= 2 and not GENERIK.match(nm):
        return nm
    a = _alamat(p)   # nama hanya merek ("Honda") -> beri lokasi supaya jelas
    lok = _inti_jalan(a.get("jalan")) or a.get("desa") or ""
    return _rapikan(f"{nm} {lok}") if lok else nm


# ---------------------------------------------------------------- klasifikasi
def _kategori(p):
    """Tentukan satu kategori untuk satu tempat (atau None)."""
    nm, t = p["name"], (p.get("type") or "").lower()
    tags = p.get("tags") or {}
    am, shop, office = tags.get("amenity", ""), tags.get("shop", ""), tags.get("office", "")

    # SPBU Pertamina
    if t == "gas station" or am == "fuel" or re.search(r"\b(spbu|pertamina)\b", nm, re.I):
        if SPBU_BUKAN.search(nm) or re.search(r"nitrogen|auto maintenance", nm + " " + t, re.I):
            return None
        merek = (tags.get("brand", "") + " " + tags.get("operator", "")).lower()
        if re.search(r"(shell|vivo|\bbp\b|akr|exxon|mobil)", merek):
            return None
        if re.search(r"(spbu|pertamina)", nm + " " + merek, re.I) or NO_SPBU.search(nm):
            return "spbu"
        return None

    # minimarket
    if MINIMARKET.search(nm) and not BENGKEL_MOTOR.search(nm) and not re.search(r"(koperasi|\bkop\b|\bksp\b)", nm, re.I):
        return "minimarket"
    if t in ("convenience store", "supermarket", "grocery") or shop in ("convenience", "supermarket"):
        return None   # toko kelontong biasa tidak dihitung

    # bank besar
    if t == "bank" or am == "bank" or re.search(r"\bbank\b", nm, re.I) or BANK_BESAR.search(nm):
        if BANK_BUKAN.search(nm) or am == "atm":
            if re.search(r"(\bbpr\b|perkreditan|pegadaian|finance|asuransi|mandiri utama)", nm, re.I) \
                    and not re.search(r"(koperasi|\bksp\b|\bkud\b|\bbmt\b|\batm\b|agen)", nm, re.I):
                return "perkantoran"
            return None
        return "bank" if BANK_BESAR.search(nm) else None

    # otomotif (motor saja)
    oto = t in ("auto maintenance", "motorcycle shop", "auto dealership", "auto parts", "tire store", "automotive") \
        or shop in ("motorcycle", "motorcycle_repair", "motorcycle_parts", "car_repair", "car_parts", "car", "tyres") \
        or re.search(r"\b(bengkel|ahass|sparepart|spare part|onderdil|variasi motor)\b", nm, re.I)
    if oto:
        if MOBIL.search(nm) or shop in ("car", "car_repair", "car_parts") and not re.search(r"motor", nm, re.I):
            return None
        if BUKAN_OTO.search(nm):
            return None
        if MERK_MOTOR.search(nm) and (BENGKEL_RESMI_KATA.search(nm) or t in ("auto dealership", "motorcycle shop")
                                       or shop == "motorcycle"):
            return "bengkel_resmi"
        if AKSESORIS.search(nm) or shop == "motorcycle_parts":
            return "aksesoris"
        motorish = t == "motorcycle shop" or shop in ("motorcycle", "motorcycle_repair") or re.search(r"motor", nm, re.I)
        if motorish and not re.search(r"(dealer|showroom|sorum|kredit|leasing)", nm, re.I):
            return "bengkel_trad"
        return None

    # pabrik / gudang
    # tipe Esri "Factory"/"Warehouse" sering salah (warung, toko buah) -> nama harus mendukung
    badan = re.match(r"\s*(pt|cv|ud)\b", nm, re.I)
    if PABRIK.search(nm) or ((t in ("factory", "industrial zone") or tags.get("man_made") == "works"
                              or tags.get("landuse") == "industrial"
                              or tags.get("building") in ("industrial", "factory")) and badan):
        return "pabrik"
    if GUDANG.search(nm) or ((t == "warehouse" or tags.get("building") == "warehouse"
                              or tags.get("industrial") == "warehouse") and badan):
        return "gudang"

    # pemerintahan
    if PEMERINTAH.search(nm) and not PEMERINTAH_BUKAN.search(nm):
        return "pemerintahan"
    if (am in ("townhall", "police", "courthouse") or office == "government") and not PEMERINTAH_BUKAN.search(nm):
        return "pemerintahan"

    # sekolah
    typ_sekolah = t in ("school", "college", "university") or am in ("school", "college", "university")
    if SEKOLAH_KUAT_RE.search(nm) or (typ_sekolah and SEKOLAH.search(nm)):
        return None if SEKOLAH_BUKAN.search(nm) else "sekolah"
    if typ_sekolah:
        return None

    # perkantoran
    if EKSPEDISI.search(nm) and not KANTOR_BUKAN.search(nm):
        return "perkantoran"
    if (t in ("office", "business facility", "shipping center", "post office") or office or KANTOR.search(nm)) \
            and not KANTOR_BUKAN.search(nm) and KANTOR.search(nm):
        return "perkantoran"
    return None


def _prioritas(k, nm):
    if k == "sekolah":
        for i, pola in enumerate((r"(universitas|univ\b|institut|sekolah tinggi|politeknik|poltek|akademi|\bst[a-z]{2,3}\b|\buin\b)",
                                  r"(\bsma|\bsmk|madrasah aliyah|\bman\b|\bma\b|\bslta)",
                                  r"(pondok|ponpes|pesantren|\bpp\b)",
                                  r"(\bsmp|\bmts|tsanawiyah)")):
            if re.search(pola, nm, re.I):
                return i
        return 4
    if k == "pemerintahan":
        if re.match(r"\s*(kantor (kecamatan|camat|kelurahan|lurah|desa|kepala desa|bupati|wali ?kota)|balai desa|"
                    r"kecamatan|kelurahan|pemkab|pemkot|pendopo)", nm, re.I):
            return 0
        if re.search(r"(polsek|polres|koramil|kodim|samsat|pajak|kpp|kua|urusan agama|pengadilan)", nm, re.I):
            return 1
        return 2
    if k == "perkantoran":
        return 0 if EKSPEDISI.search(nm) else 1
    return 0


def kelompokkan(tempat, lat, lon, radius_m=1000):
    """tempat: list dict {name,type?,tags?,lat,lon,dist,src,...}. Hasil: {kunci: [nama,...]} (0-6 nama)."""
    hasil = {k: [] for _, _, items in STRUKTUR for k, _ in items}
    dipakai = []   # (kategori, norm, lat, lon)
    nomor_spbu = set()
    for p in sorted(tempat, key=lambda p: p.get("dist", 0)):
        if p.get("dist", 0) > radius_m:
            continue
        nm = (p.get("name") or "").strip()
        if len(nm) < 3 or nm.lower() in ("toko", "warung", "rumah", "kantor", "sekolah", "bengkel"):
            continue
        k = _kategori(p)
        if not k:
            continue
        n = _norm(nm)
        # duplikat: nama sama/mirip & kategori sama dalam 150 m (OSM + Esri, beberapa kata kunci)
        if any(u[0] == k and (u[1] == n or (len(min(u[1], n, key=len)) >= 5 and (u[1] in n or n in u[1])))
               and geo.dist_m(p["lat"], p["lon"], u[2], u[3]) < 150 for u in dipakai):
            continue
        if len(hasil[k]) >= MAKS_PER_BUTIR * 3:
            continue
        if k == "spbu":
            label, nomor = _nama_spbu(p)
            if nomor and nomor in nomor_spbu:
                continue
            if nomor:
                nomor_spbu.add(nomor)
            elif any(geo.dist_m(p["lat"], p["lon"], u[2], u[3]) < 250 for u in dipakai if u[0] == "spbu"):
                continue
        elif k == "minimarket":
            merek = next((v for key, v in MEREK_MINI if key in nm.lower()), "")
            label = _nama_cabang(p, merek) if merek else _rapikan(nm)
        elif k == "bengkel_resmi":
            label = _nama_resmi(p)
        elif k == "bank":
            merek = next((v for pola, v in MEREK_BANK if re.search(pola, nm, re.I)), "")
            if merek and any(u[0] == k and u[4] == merek and geo.dist_m(p["lat"], p["lon"], u[2], u[3]) < 150
                             for u in dipakai):
                continue   # bank yang sama dari sumber lain
            label = _nama_cabang(p, merek, MEREK_BANK_HAPUS) if merek else _rapikan(nm)
            n = merek or n
        elif k == "pemerintahan":
            label = _rapikan(nm)
            for pola, ganti in INGGRIS:
                label = re.sub(pola, ganti, label, flags=re.I)
            label = _nama_resmi({**p, "name": label})
        elif k == "sekolah":
            label = _rapikan(nm.split(",")[0])
            for pola, ganti in SINGKATAN_SEKOLAH:
                label = re.sub(pola, ganti, label, flags=re.I)
        elif k == "perkantoran":
            label = re.sub(r"^pos indonesia\b", "Kantor Pos", re.sub(r"\s+\d+$", "", _rapikan(nm)), flags=re.I)
            label = _nama_resmi({**p, "name": label})
        else:
            label = _rapikan(nm)
        # label sama (mis. "Village Office Asrikaton" = "Kantor Desa Asrikaton") dalam 300 m -> satu saja
        if any(u[0] == k and u[5] == _norm(label) and geo.dist_m(p["lat"], p["lon"], u[2], u[3]) < 300
               for u in dipakai):
            continue
        dipakai.append((k, n, p["lat"], p["lon"], n if k == "bank" else "", _norm(label)))
        hasil[k].append({"name": label, "dist": p.get("dist", 0)})
    out = {}
    for k, lst in hasil.items():
        lst.sort(key=lambda x: (_prioritas(k, x["name"]), x["dist"]))
        nama, lihat = [], set()
        for x in lst:
            nx = _norm(x["name"])
            angka = re.findall(r"\d+", x["name"])
            if any(nx != _norm(s) and angka == re.findall(r"\d+", s)
                   and SequenceMatcher(None, nx, _norm(s)).ratio() >= 0.9 for s in nama) \
                    or any(min(len(nx), len(_norm(s))) >= 12 and (nx in _norm(s) or _norm(s) in nx) for s in nama):
                continue   # salah ketik sumber data ("Kedongdoro" / "Kedungdoro") -> satu saja
            if nx in lihat:   # label sama (mis. dua cabang di jalan yang sama) -> beri nomor
                x["name"] = f"{x['name']} {sum(1 for s in nama if s.startswith(x['name'])) + 1}"
            lihat.add(_norm(x["name"]))
            nama.append(x["name"])
        out[k] = nama[:MAKS_PER_BUTIR]
    return out


def status_grup(hasil, items):
    return "Ada" if any(hasil.get(k) for k, _ in items) else "Tidak Ada"
