# VitoExplorer VE

[![Windows MSMQ](https://github.com/rafaelvitoadrian/VitoExplorer/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/rafaelvitoadrian/VitoExplorer/actions/workflows/windows.yml)

Aplikasi desktop Windows x64 untuk memeriksa dan mengelola Microsoft Message Queuing (MSMQ). Versi awal ini menggunakan Rust, egui dan Win32. Mulailah dengan queue uji. Lihat [cakupan fitur dan bukti pengujian](docs/FEATURES.md#checklist-fase) sebelum memakai data produksi.

## Instalasi

1. Aktifkan **Microsoft Message Queue (MSMQ) Server** di Windows Features atau Server Manager. Pastikan layanan `MSMQ` berjalan. Queue publik membutuhkan integrasi Active Directory.
2. Unduh **VitoExplorer-VE-Setup-x64.exe** dari [GitHub Releases](https://github.com/rafaelvitoadrian/VitoExplorer/releases). Cocokkan hasil `Get-FileHash .\VitoExplorer-VE-Setup-x64.exe -Algorithm SHA256` dengan SHA-256 pada catatan rilis.
3. Jalankan installer, kemudian buka **VitoExplorer VE** dari Start. Aplikasi terpasang untuk pengguna saat ini dan menggunakan DirectX 12.

## Memeriksa pesan

Koneksi lokal `.` dibuka dalam mode **Read-only**. Pilih queue dari panel kiri untuk membaca satu halaman berisi hingga 500 pesan dengan peek. Pilih pesan untuk melihat properti dan pratinjau body. Filter dan kolom XPath atau JSONPath hanya bekerja pada halaman aktif. Statistik dapat diperbarui setiap 15 detik.

Untuk menambahkan komputer, isi nama host dan tekan **Hubungkan**. Koneksi remote dan queue sistem hanya mendukung pembacaan. Hak akses Windows dan konfigurasi MSMQ di server menentukan informasi yang tersedia.

## Mengubah data

Lepas centang **Read-only** pada koneksi lokal jika ingin menulis. Pilih kembali queue setelah daftar diperbarui. Periksa nama, jumlah pesan dan tujuan pada dialog konfirmasi.

- Move antar-queue transactional lokal menggunakan satu transaksi MSMQ. Jika status commit tidak pasti, periksa kedua queue sebelum mencoba lagi.
- Pada queue nontransactional, aplikasi memverifikasi salinan sebelum menghapus sumber. Gangguan di antara kedua langkah dapat menyisakan duplikat.
- Pengiriman ulang membuat ID dan waktu kirim baru. Arsip VE dapat memuat data sensitif dalam bentuk terbaca. Simpan di lokasi yang terlindungi.
- Purge dapat ikut menghapus pesan yang baru tiba setelah hitungan terakhir. Hentikan produsen dan konsumen sebelum operasi massal bila cakupan harus tetap.

## Struktur dan rilis

| Crate | Tanggung jawab |
|---|---|
| `msmq-sys` | Binding Windows, handle, cursor, properti dan transaksi MSMQ |
| `msmq-core` | Validasi operasi, mock, arsip, filter dan pratinjau |
| `app` | Panel dock, tabel virtual dan worker per koneksi |

[GitHub Actions](.github/workflows/windows.yml) memakai Rust stable MSVC di Windows Server 2022. Runner mengaktifkan MSMQ untuk tes integrasi pada queue sementara dengan awalan `test_ve_`. Tag `vX.Y.Z` harus cocok dengan versi workspace. Setelah pemeriksaan dan uji peluncuran lulus, job rilis mengunggah satu installer EXE. GitHub menyediakan arsip kode sumber secara otomatis.
