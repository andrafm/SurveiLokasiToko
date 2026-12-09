@echo off
rem Build ulang SurveiLokasiToko.exe (satu file, portable) dengan Nuitka.
rem Butuh: Python 3.10 + "pip install nuitka zstandard ordered-set".
rem Compiler MinGW disimpan di build\nc (path pendek: path panjang di AppData membuat GCC gagal).
rem Hasil: Portable\SurveiLokasiToko.exe + PANDUAN.txt
cd /d "%~dp0.."
set "NUITKA_CACHE_DIR=%CD%\build\nc"
python -m nuitka --onefile --assume-yes-for-downloads --mingw64 ^
 --enable-plugin=tk-inter --windows-console-mode=disable ^
 --windows-icon-from-ico=assets/ikon.ico --include-data-dir=assets=assets ^
 --company-name=AndraFM --product-name="Survei Lokasi Toko" --file-description="Survei Lokasi Toko" ^
 --file-version=1.1.1.0 --product-version=1.1.1.0 --copyright="(c) 2026 AndraFM" ^
 --onefile-tempdir-spec="{CACHE_DIR}/AndraFM/SurveiLokasiToko/1.1.1" ^
 --nofollow-import-to=unittest,pydoc,doctest,pdb,lib2to3,distutils,setuptools,pip,test,idlelib,turtle,turtledemo,sqlite3,asyncio,xmlrpc,tkinter.test,tkinter.tix,openpyxl,PIL,numpy ^
 --noinclude-data-files="tcl/tzdata/**" --noinclude-data-files="tcl/msgs/**" --noinclude-data-files="tk/msgs/**" ^
 --noinclude-data-files="tk/demos/**" --noinclude-data-files="tk/images/**" ^
 --noinclude-data-files="tcl/encoding/euc-*" --noinclude-data-files="tcl/encoding/gb*" --noinclude-data-files="tcl/encoding/big5*" ^
 --noinclude-data-files="tcl/encoding/shiftjis*" --noinclude-data-files="tcl/encoding/jis*" --noinclude-data-files="tcl/encoding/ksc*" ^
 --noinclude-data-files="tcl/encoding/cp9*" --noinclude-data-files="tcl/encoding/cns*" --noinclude-data-files="tcl/encoding/mac*" ^
 --output-dir=build --output-filename=SurveiLokasiToko.exe app.py
if errorlevel 1 (
  echo BUILD GAGAL - lihat pesan di atas.
  pause
  exit /b 1
)
if not exist Portable mkdir Portable
copy /y build\SurveiLokasiToko.exe Portable\ >nul
copy /y PANDUAN.txt Portable\ >nul
echo Selesai: Portable\SurveiLokasiToko.exe
pause
