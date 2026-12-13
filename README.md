# NgeBackup

Aplikasi desktop ringan untuk mendeteksi kartu SD / USB kamera, mem-backup foto & video ke folder project bertanggal (`YYYY-MM-DD_NamaProject`), memverifikasi integritas file dengan checksum XXH3, mendeteksi duplikat secara global, serta menyediakan preview langsung dari kartu.

## Fitur Utama

- **Deteksi Kartu Kamera Otomatis**: Mendeteksi kartu dengan struktur `DCIM/`, `PRIVATE/M4ROOT`, `PRIVATE/AVCHD`, `AVCHD`, `PRIVATE/PANA_GRP`, `CONTENTS/CLIPS001`, `MP_ROOT`, atau `XDROOT`.
- **Notifikasi & System Tray**: Hidup di system tray, otomatis berjalan saat login (`--hidden`), serta mengirim notifikasi saat kartu terdeteksi, selesai backup, atau gagal.
- **Struktur Project Bertanggal**: Folder project berformat `YYYY-MM-DD_Nama` dengan pemisahan otomatis `Photo/` dan `Video/`, serta penyertaan file sidecar (`XML`, `XMP`, `SRT`).
- **Verifikasi Checksum XXH3**: Setiap file di-hash saat disalin lalu dibaca ulang dari disk tujuan untuk memastikan data 100% utuh.
- **Deteksi Duplikat Global**: Indeks SQLite mencatat hash file yang sudah dibackup agar file yang sama tidak disalin ulang.
- **Preview Langsung dari Kartu**: Thumbnail foto (termasuk JPEG tertanam pada file RAW) dan video (via `ffmpeg`), serta buka video di player sistem.
- **Eject & Hapus Aman**: Eject otomatis (`udisksctl`) hanya jika semua file terverifikasi. Opsi hapus file dari kartu hanya aktif jika 100% terverifikasi dan memerlukan konfirmasi eksplisit (tanpa format filesystem).

## Prasyarat Sistem (Linux / Debian / Ubuntu / PikaOS)

Install library development Tauri dan dependensi runtime:

```bash
sudo apt install npm libwebkit2gtk-4.1-dev build-essential curl wget file libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev ffmpeg udisks2
```

Untuk menampilkan ikon system tray di GNOME Shell, aktifkan ekstensi Status Icons:

```bash
gnome-extensions enable status-icons@gnome-shell-extensions.gcampax.github.com
```

## Pengembangan

```bash
npm install
npm run tauri dev
```

Menjalankan unit test core library (tidak membutuhkan GTK/WebKit):

```bash
cargo test -p ngebackup-core
```

Build paket `.deb` dan `AppImage`:

```bash
npm run tauri build
```
