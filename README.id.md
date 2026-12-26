# RustCMD

Terminal Windows dengan shell bergaya CMD buatan sendiri, ditulis dengan Rust. Jalankan agent AI seperti Claude Code, Codex, atau Aider, dan terminal kedua langsung terbuka di sebelahnya.

[English](README.md) · [Unduh](https://github.com/thumanggors/rustcmd/releases/latest) · [Laporkan masalah](https://github.com/thumanggors/rustcmd/issues/new/choose)

![RustCMD dengan tema Cyberpunk, menjalankan dir, pipe ke findstr, dan set /a](docs/assets/shell.png)

## Kemampuan

- **Perintah CMD, tanpa CMD.** `dir`, `copy`, `del`, `set`, dan perintah bawaan lain ditulis ulang dengan Rust. Pipe, redirect, `&&`, `||`, `&`, dan `%NAMA%` bisa dipakai. Variabel baru diisi setelah perintah dibaca, jadi isinya tidak bisa menyisipkan `|` atau `&`.
- **Layar terbagi untuk agent AI.** Jalankan `claude`, `codex`, `gemini`, `aider`, `opencode`, atau agent lain yang dikenal, dan terminal kedua terbuka di folder yang sama. Sisi itu tertutup lagi saat agent selesai, kecuali sudah Anda pakai.
- **Tempel gambar sebagai alamat file.** Tekan `Ctrl+V` saat papan klip berisi gambar. RustCMD menyimpannya sebagai PNG lalu mengetikkan alamatnya. File yang disalin di Explorer atau diseret ke jendela juga bisa.
- **Program interaktif.** Python, `git log`, dan vim berjalan lewat konsol semu Windows (ConPTY).
- **Branch git di prompt**, dibaca langsung dari `.git/HEAD`.
- **Enam tema, plus buatan sendiri.** Matrix, Amber CRT, Cyberpunk, Dracula, Nord, dan CMD Klasik. Tema sendiri cukup satu file TOML. Efek scanline dan glow bisa dimatikan.

| Layar terbagi untuk agent | Pengaturan |
| --- | --- |
| ![Agent di kiri, terminal kedua di kanan](docs/assets/ai-split.png) | ![Pengaturan tema, huruf, dan efek](docs/assets/settings.png) |

<sub>Gambar layar terbagi memakai skrip pengganti bernama <code>claude</code>, bukan sesi agent sungguhan.</sub>

## Pasang

Butuh Windows 10 64-bit (1809 atau lebih baru) atau Windows 11.

1. Unduh `RustCMD-Setup.exe` dari [rilis terbaru](https://github.com/thumanggors/rustcmd/releases/latest).
2. Jalankan. Pemasang belum ditandatangani secara digital, jadi SmartScreen mungkin menampilkan peringatan. File `.sha256` tersedia untuk memeriksa hasil unduhan.
3. Buka RustCMD dari Start Menu, dari `Win+R` dengan `rustcmd`, atau klik kanan folder lalu pilih **Buka RustCMD di sini**. Di Windows 11, menu itu ada di **Tampilkan opsi lainnya**.

> [!WARNING]
> Versi rilis selalu berjalan sebagai administrator, begitu juga semua program yang dibuka di dalamnya, termasuk agent AI. Jika tidak menginginkannya, pakai versi debug: `cargo run` berjalan tanpa hak administrator.

## Pakai

```bat
dir /b | findstr toml && echo ketemu
set /a X=2*(3+4)
theme dracula
help copy
```

Opsi, lewat `Win+R` atau pintasan:

- `rustcmd /d "D:\proyek"` mulai di folder itu.
- `rustcmd /k "git status"` menjalankan perintah dan membiarkan jendela terbuka.

Ketik `help` untuk semua perintah dan tombol. Yang paling sering dipakai:

| Tombol | Fungsi |
| --- | --- |
| `Ctrl+T` / `Ctrl+W` | Buka / tutup tab |
| `Ctrl+Shift+D` | Bagi layar, atau tutup sisi kedua |
| `Ctrl+Shift+←` / `Ctrl+Shift+→` | Pindah sisi |
| `Ctrl+C` | Salin teks terpilih, atau hentikan program |
| `Ctrl+V` | Tempel teks, gambar, atau file |
| `Ctrl+,` | Pengaturan |

## Batasan

- `if`, `for`, `call`, `start`, dan `pushd` belum ada di prompt. File `.bat` dan `.cmd` tetap jalan karena diserahkan ke `cmd.exe` milik Windows.
- Hanya untuk Windows, dan antarmukanya hanya berbahasa Indonesia.

## Rakit sendiri

Butuh [Rust](https://rustup.rs) stabil terbaru dengan toolchain MSVC. Untuk membuat pemasang, perlu juga [Inno Setup 6](https://jrsoftware.org/isinfo.php).

```powershell
git clone https://github.com/thumanggors/rustcmd
cd rustcmd
cargo run          # versi debug, tanpa hak administrator
cargo test
.\rakit.ps1        # uji, rakit, lalu buat dist\RustCMD-Setup.exe
```

## Kontribusi dan lisensi

Laporan masalah dan pull request boleh ditulis dalam bahasa Indonesia atau Inggris; lihat [CONTRIBUTING.md](CONTRIBUTING.md). Lisensi [MIT](LICENSE). Font JetBrains Mono memakai [SIL Open Font License](fonts/OFL.txt).
