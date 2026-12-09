"""Membuat ikon aplikasi (pin lokasi merah berisi ban) -> assets/ikon.ico & assets/ikon.png.

Jalankan sekali bila ingin mengubah ikon:  python tools/buat_ikon.py
Butuh Pillow (hanya untuk membuat ikon, aplikasi tidak memerlukannya).
"""
import math
import os

from PIL import Image, ImageDraw, ImageFilter

S = 1024  # digambar besar lalu diperkecil supaya halus
MERAH = (229, 57, 53, 255)
MERAH_GELAP = (183, 28, 28, 255)
BAN = (38, 41, 46, 255)
PUTIH = (255, 255, 255, 255)


def pin(size=S):
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    cx, cy, r = size / 2, size * 0.38, size * 0.30
    tip = size * 0.95
    a = math.acos(r / (tip - cy))
    pl = (cx - r * math.sin(a), cy + r * math.cos(a))
    pr = (cx + r * math.sin(a), cy + r * math.cos(a))

    # bayangan halus
    sh = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ds = ImageDraw.Draw(sh)
    o = size * 0.02
    ds.ellipse([cx - r, cy - r + o, cx + r, cy + r + o], fill=(0, 0, 0, 90))
    ds.polygon([(pl[0], pl[1] + o), (pr[0], pr[1] + o), (cx, tip + o)], fill=(0, 0, 0, 90))
    img.alpha_composite(sh.filter(ImageFilter.GaussianBlur(size * 0.015)))
    d = ImageDraw.Draw(img)

    def bentuk(dr, warna, dy=0.0):
        d.ellipse([cx - r - dr, cy - r - dr + dy, cx + r + dr, cy + r + dr + dy], fill=warna)
        d.polygon([(pl[0] - dr, pl[1] + dy), (pr[0] + dr, pr[1] + dy), (cx, tip + dr * 0.6 + dy)], fill=warna)

    bentuk(0, MERAH_GELAP, dy=size * 0.006)
    bentuk(-size * 0.012, MERAH)
    # ban di tengah: cincin putih, ban gelap beralur, velg terang
    rw = r * 0.62
    d.ellipse([cx - rw, cy - rw, cx + rw, cy + rw], fill=PUTIH)
    rt = rw * 0.86
    d.ellipse([cx - rt, cy - rt, cx + rt, cy + rt], fill=BAN)
    for i in range(16):
        t = 2 * math.pi * i / 16
        d.line([(cx + math.cos(t) * rt * 0.80, cy + math.sin(t) * rt * 0.80),
                (cx + math.cos(t) * rt * 0.98, cy + math.sin(t) * rt * 0.98)],
               fill=(90, 95, 103, 255), width=int(size * 0.014))
    rv = rt * 0.52
    d.ellipse([cx - rv, cy - rv, cx + rv, cy + rv], fill=(220, 223, 228, 255))
    rh = rv * 0.36
    for i in range(5):
        t = 2 * math.pi * i / 5 - math.pi / 2
        d.line([(cx + math.cos(t) * rh, cy + math.sin(t) * rh), (cx + math.cos(t) * rv * 0.92, cy + math.sin(t) * rv * 0.92)],
               fill=(150, 155, 163, 255), width=int(size * 0.02))
    d.ellipse([cx - rh, cy - rh, cx + rh, cy + rh], fill=MERAH)
    return img


def main():
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out = os.path.join(root, "assets")
    os.makedirs(out, exist_ok=True)
    big = pin()
    big.resize((256, 256), Image.LANCZOS).save(os.path.join(out, "ikon.png"))
    for n in (20, 24, 28, 32):  # ikon kecil di kepala aplikasi (dipilih sesuai skala layar)
        big.resize((n, n), Image.LANCZOS).save(os.path.join(out, f"ikon_{n}.png"))
    big.save(os.path.join(out, "ikon.ico"), sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48),
                                                  (64, 64), (128, 128), (256, 256)])
    print("Ikon dibuat di", out)


if __name__ == "__main__":
    main()
