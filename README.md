# VitoExplorer VE

[![Windows MSMQ](https://github.com/rafaelvitoadrian/VitoExplorer/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/rafaelvitoadrian/VitoExplorer/actions/workflows/windows.yml)

Aplikasi desktop Windows x64 untuk memeriksa dan mengelola Microsoft Message Queuing (MSMQ). Aplikasi ini menggunakan Rust, egui dan Win32. Mulailah dengan queue uji. Lihat [cakupan fitur dan bukti pengujian](docs/FEATURES.md#checklist-fase) sebelum memakai data produksi.

![Tampilan VitoExplorer VE dengan data contoh](docs/msmq-preview.png)

*Render egui menggunakan data simulasi. Saat dijalankan, aplikasi membaca queue MSMQ milik pengguna.*

## Menjalankan versi portabel

1. Unduh **VitoExplorer.exe** dari [GitHub Releases](https://github.com/rafaelvitoadrian/VitoExplorer/releases/latest), lalu buka langsung dengan klik ganda.
2. Gunakan Windows x64 dengan DirectX 12 dan fitur **Microsoft Message Queue (MSMQ) Server** aktif. Aktifkan MSMQ melalui Windows Features atau Server Manager jika perlu. Queue publik membutuhkan integrasi Active Directory.

Jika ingin memeriksa unduhan, bandingkan hasil `Get-FileHash .\VitoExplorer.exe -Algorithm SHA256` dengan nilai di catatan rilis. Pengaturan yang disimpan memakai profil pengguna Windows melalui `%LOCALAPPDATA%\VitoExplorer`.

## Memeriksa pesan

Pilih komputer di **Servers**, lalu buka **Private Queues** atau grup lainnya. Semua koneksi dimulai dalam mode **Read-only**. Tambah host lewat **File → Add Computer**. Informasi yang tersedia bergantung pada izin Windows dan konfigurasi MSMQ. Klik kanan outgoing queue untuk melihat status pengiriman, jumlah dan ukuran pesan. Pada koneksi writable, dialog ini menyediakan pause dan resume.

- Gunakan **Queue → Open Queue by Name** untuk membuka private atau public queue yang diketahui namanya. Akses peek tetap mengikuti izin Windows. Klik queue untuk peek. Ctrl+klik atau klik tengah membuka tab baru. Ctrl+Tab berpindah tab, Ctrl+W menutupnya.
- Atur **Limit** dari 10 sampai 10.000 baris per halaman. Statistik dan daftar pesan memiliki kontrol **Refresh** terpisah. Waktu ditampilkan dalam UTC.
- Klik judul kolom untuk mengurutkan dan klik kanan untuk mengelompokkan. Isi filter di bawah judul, misalnya `order%paid` atau `>=1024` pada Body size. Ctrl+F membuka filter lanjutan. Filter dan urutan tabel berlaku pada halaman aktif. Gunakan **Search Queue** untuk menerapkan filter, urutan dan grup pada seluruh queue. **Previous** dan **Next** membaca ulang queue dan memakai batas halaman yang dipilih.
- Buka **View → Add/Remove Columns** untuk XPath, JSONPath atau regex seperti `re:order=([0-9]+)`. Simpan pengaturan dengan Ctrl+Shift+S. Nilai filter kolom tersimpan di profil Windows.
- Pilih pesan untuk melihat body dan extension. Klik ganda untuk properti dan editor. **View → Body Compression** mendukung GZip dan Deflate. NRBF dibaca sebatas header, tanpa deserialisasi objek.

## Mengubah data

Lepas centang **Read-only** pada koneksi yang ingin ditulisi. Pada queue remote, gunakan **Queue → Set Remote Transaction Mode** dan pilih jenis yang akan diverifikasi oleh MSMQ. Pilih kembali queue setelah daftar diperbarui. Periksa nama, jumlah pesan dan tujuan pada dialog konfirmasi.

- **Message → Move to Subqueue** memindahkan pesan dari antrean utama lokal ke subqueue dan mempertahankan Message ID. Panel **Subqueues** menampilkan subqueue yang ditemukan oleh MSMQ. **Return to Parent Queue** mengembalikan pesan dengan Message ID yang sama. **Open Subqueue** juga bisa membuka subqueue berdasarkan nama.
- **Load Balance** membagi seleksi secara bergilir ke queue bertipe sama. Untuk queue nontransactional, tujuan dapat berada di host lain jika MSMQ dapat memverifikasi identitasnya.
- Untuk administrasi public queue remote, pilih komputer tujuan, gunakan **New Queue** atau klik kanan public queue untuk properti, izin dan hapus. Jalur ini memerlukan Active Directory dan belum diuji pada domain nyata.
- Buka **File → New Window** untuk seret pesan ke queue pada jendela VitoExplorer lain. Tahan Ctrl untuk menyalin. Konfirmasi muncul pada jendela sumber.
- Move antar-queue transactional lokal menggunakan satu transaksi MSMQ. Jika status commit tidak pasti, periksa kedua queue sebelum mencoba lagi.
- Pada queue nontransactional, aplikasi memverifikasi salinan sebelum menghapus sumber. Gangguan di antara kedua langkah dapat menyisakan duplikat.
- **Queue → Back Up All Messages** menyimpan semua pesan yang dapat di-peek ke satu file baru berakhiran `.vebackup`. **Restore Message Backup** memeriksa keutuhan file dan menampilkan jumlah pesan sebelum konfirmasi. Backup hanya dipublikasikan bila urutan ID cocok dalam dua pemindaian. Jika pesan berubah di tengah proses, ulangi saat queue stabil. Pada restore nontransactional, kegagalan setelah beberapa pengiriman dapat meninggalkan sebagian pesan di tujuan.
- Pengiriman ulang membuat ID dan waktu kirim baru. Arsip VE dapat memuat data sensitif dalam bentuk terbaca. Simpan di lokasi yang terlindungi.
- **Purge** memeriksa kembali ID pesan yang ditinjau lalu menghapus per ID. Gunakan **Stop** untuk membatalkan operasi. Pada queue nontransactional penghapusan yang sudah terjadi bersifat permanen. **Delete Queue** menghapus seluruh antrean termasuk pesan yang baru masuk.
- **Queue → Permissions** menerima nama pengguna atau grup Windows. Pilih hak akses, klik **Check name and stage Allow**, periksa SID dan perubahan izin, lalu klik **Review changes** untuk menuju konfirmasi akhir.
- Editor membuka teks UTF-8 dan UTF-16 dengan BOM hingga 4 MiB dalam beberapa bagian. Saat mengirim ulang, sesuaikan Priority, Recoverable, AppSpecific dan Body type sesuai kebutuhan. Ukuran payload yang dikirim termasuk extension dibatasi 4 MiB.

## Pertukaran data

Gunakan Ctrl+S dan Ctrl+L untuk arsip `.ve`. Impor definisi menerapkan konfigurasi ke queue aktif dengan tipe transaksi yang sama. Menu **Message** menyediakan ekspor dan impor body mentah serta CSV. Seret file ke daftar pesan untuk meninjau impor. CSV VE memakai kolom Label, Priority, Delivery, BodyType, AppSpecific, CorrelationId, BodyHex dan ExtensionHex. Bidang biner menggunakan awalan `0x`. Untuk data teks UTF-8, format CSV dua kolom Label dan Body juga tersedia.

Untuk **Bulk Paste**, pilih pesan atau salin dahulu dengan Ctrl+C lalu buka tujuan pada komputer yang sama. Untuk mengirim ulang pesan journal atau dead-letter, gunakan **Requeue to…** dan periksa tujuan. Pesan asli tetap tersimpan.

**Queue → Export Schema Set** menyimpan definisi queue dari daftar aktif. **Apply Schema Set** menampilkan perubahan dan meminta pengguna memilih definisi yang akan dibuat atau diperbarui. **File → Save Project** menyimpan daftar komputer. **Custom Folders** mengelompokkan queue dengan filter nama.

## Struktur dan rilis

| Crate | Tanggung jawab |
|---|---|
| `msmq-sys` | Binding Windows, handle, cursor, properti dan transaksi MSMQ |
| `msmq-core` | Validasi operasi, mock, arsip, filter dan pratinjau |
| `app` | Panel dock, tabel virtual dan worker per koneksi |

[GitHub Actions](.github/workflows/windows.yml) memakai Rust stable MSVC di Windows Server 2022. Runner mengaktifkan MSMQ untuk tes integrasi pada queue sementara dengan awalan `test_ve_`. Tag `vX.Y.Z` harus cocok dengan versi workspace. Setelah pemeriksaan dan uji peluncuran lulus, job rilis mengunggah satu EXE portabel. GitHub menyediakan arsip kode sumber secara otomatis.

## Validasi deployment MSMQ

Di mesin Windows yang tergabung dengan domain, jalankan probe Active Directory dengan akun yang memiliki akses baca directory. Probe remote memakai queue uji privat yang sudah tersedia dan tidak mengambil pesan dari antrean.

```powershell
cargo test --locked -p msmq-sys --test deployment verifies_active_directory_inventory -- --ignored --nocapture
$env:VE_MSMQ_TEST_REMOTE_HOST = "msmq-test.example.com"
$env:VE_MSMQ_TEST_REMOTE_QUEUE = "test_ve_read"
cargo test --locked -p msmq-sys --test deployment verifies_remote_inventory_and_peek -- --ignored --nocapture
```
