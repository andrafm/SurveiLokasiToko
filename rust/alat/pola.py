"""Salin pola regex & daftar merek dari core/faktor.py ke rust/src/pola_faktor.rs (tanpa ketik ulang)."""
import os, re, sys
AKAR = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, AKAR)
from core import faktor as f   # noqa: E402

r = lambda s: 'r#"' + s + '"#'
o = ["//! Dibangkitkan dari core/faktor.py oleh alat/pola.py. Jangan diubah dengan tangan.",
     "use crate::pycompat::Re;", "use std::sync::LazyLock;", ""]
for n, v in vars(f).items():
    if isinstance(v, re.Pattern):
        fn = "new_i" if v.flags & re.I else "new"
        o.append(f"pub static {n}: LazyLock<Re> = LazyLock::new(|| Re::{fn}({r(v.pattern)}));")
o.append("pub static MEREK_MINI: &[(&str, &str)] = &[" + ", ".join(f'("{a}", "{b}")' for a, b in f.MEREK_MINI) + "];")
o.append("pub static MEREK_MINI_HAPUS: LazyLock<Vec<Re>> = LazyLock::new(|| MEREK_MINI.iter()"
         ".map(|x| Re::new_i(&crate::pycompat::lolos(x.0))).collect());")
o.append("pub static MEREK_BANK_HAPUS: LazyLock<Vec<Re>> = LazyLock::new(|| [" +
         ", ".join(r(p) for p in f.MEREK_BANK_HAPUS) + "].into_iter().map(Re::new_i).collect());")
for n in ("MEREK_BANK", "SINGKATAN_SEKOLAH", "INGGRIS"):
    o.append(f"pub static {n}: LazyLock<Vec<(Re, &str)>> = LazyLock::new(|| [" +
             ", ".join(f'({r(a)}, "{b}")' for a, b in getattr(f, n)) + "].into_iter().map(|(a, b)| (Re::new_i(a), b)).collect());")
open(os.path.join(AKAR, "rust", "src", "pola_faktor.rs"), "w", encoding="utf-8", newline="\n").write("\n".join(o) + "\n")
