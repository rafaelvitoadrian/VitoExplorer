# VitoExplorer VE

[![Windows MSMQ](https://github.com/rafaelvitoadrian/VitoExplorer/actions/workflows/windows.yml/badge.svg?branch=main)](https://github.com/rafaelvitoadrian/VitoExplorer/actions/workflows/windows.yml)

Aplikasi desktop Windows x64 untuk memeriksa dan mengelola Microsoft Message Queuing (MSMQ). Aplikasi ini menggunakan Rust, egui dan Win32. Mulailah dengan queue uji. Lihat [cakupan fitur dan bukti pengujian](docs/FEATURES.md#checklist-fase) sebelum memakai data produksi.

![Tampilan VitoExplorer VE dengan data contoh](docs/msmq-preview.png)

*Render egui menggunakan data simulasi. Saat dijalankan, aplikasi membaca queue MSMQ milik pengguna.*

## Menjalankan versi portabel

1. Unduh **VitoExplorer.exe** dari [GitHub Releases](https://github.com/rafaelvitoadrian/VitoExplorer/releases/latest), lalu buka langsung dengan klik ganda.
2. Gunakan Windows x64 dengan DirectX 12. Untuk terhubung ke MSMQ asli, aktifkan **Microsoft Message Queue (MSMQ) Server** melalui Windows Features atau Server Manager. Penemuan public queue memerlukan integrasi Active Directory. Untuk mencoba kedua jenis queue tanpa MSMQ atau domain, gunakan lab di bawah.

Jika ingin memeriksa unduhan, bandingkan hasil `Get-FileHash .\VitoExplorer.exe -Algorithm SHA256` dengan nilai di catatan rilis. Pengaturan yang disimpan memakai profil pengguna Windows melalui `%LOCALAPPDATA%\VitoExplorer`.

## Peralatan versi 1.1.1

Versi ini memperbarui egui, rendering font dan panel docking. Repo Guard dan audit RustSec wajib lulus sebelum publikasi. Mulai uji laptop dari A01–A05 di checklist di bawah.

### Perubahan sejak v1.0.0

- **Message → Equalize Queue Counts…** menyeimbangkan jumlah aktual pada 2–32 queue satu host, maksimal 10.000 pemindahan. Tinjau perubahan tiap queue. Hentikan produsen dan konsumen lain selama operasi. Transaksi memerlukan semua queue lokal dan transactional. Tanpa transaksi, salinan diverifikasi sebelum sumber dihapus. Jika ada kesalahan, periksa kedua sisi untuk mendeteksi penyelesaian sebagian atau duplikat.
- **Tools → Search Servers / Duplicates…** membaca maksimum 100.000 pesan dari hingga 32 queue pilihan. Cari label, ID atau Correlation ID. Pemeriksaan duplikat menghitung SHA-256 dari panjang body, body dan extension mentah hingga 256 MiB. Hanya 500 kecocokan pertama ditampilkan. **Server Dashboard…** merangkum sampel yang sudah tersedia.
- **Tools → Connection Profile…** mengatur ambang peringatan dan pemisah nama queue. **Server groups** menerima jalur seperti QA/East. Seret pegangan di sebelah komputer untuk mengurutkan atau memindahkannya. Pilih komputer lokal lalu **File → Set Startup Project** untuk menyimpan snapshot tab dan grup. Host remote menunggu dipilih. Tab dipulihkan berdasarkan nama yang ditemukan. Gunakan **Forget Startup Project** untuk membatalkan. Lindungi file project dan laporan yang memuat nama internal.
- **View → Preferences…** mengatur skala UI dan viewer awal. **Manage Views → Join columns** menambahkan kolom ke tampilan aktif. Simpan sebagai view baru. Filter Editor mendukung beberapa grup OR berisi syarat AND. Klik kanan header untuk memilih nilai atau mencari lintas halaman.
- **Queue → Apply Schema Set…** mendukung rename, duplikasi dan perbandingan sebelum perubahan lokal. Eksekusi beberapa definisi dapat berhasil sebagian. **New Message → Message properties** menyediakan Correlation ID, AppSpecific, Body type dan extension UTF-8.
- **Custom Folders** menerima aturan seperti `@Private|@Public|!archive`. Tambahkan pengecualian manual lewat pemilih queue. Log operasi berotasi pada 4 MiB dengan tiga cadangan lokal. Beberapa proses dapat menulis bersamaan sehingga log ini hanya untuk diagnosis.
- Jalankan `.\VitoExplorer.exe --lab-soak 60 | Out-String` untuk mengulang simulasi selama 60 detik. Batas durasi 1–86.400 detik. Untuk memantau memori, jalankan `./scripts/Lab-Soak.ps1 -Executable .\VitoExplorer.exe -Seconds 60` dari source tree. Skrip bersifat opsional.

Baca [checklist laptop v1.1.1](docs/TEST-1.1.md) dan [prompt ChatGPT Desktop](docs/PROMPT-1.1.md) sebelum membuka akses tulis. Di **Tools**, gunakan **Connection Profile…** untuk pengaturan host, **Queue Diagnostics…** untuk memeriksa queue, atau **Compare Two Messages…** setelah memilih dua pesan. Tema terang dan penyimpanan tampilan tersedia di **View**.

Pilih **Tools → Run All Scenarios** untuk menjalankan 20 skenario terisolasi tanpa server tambahan. Dari PowerShell gunakan `.\VitoExplorer.exe --lab-check | Out-String`.

## Mencoba dua server tanpa Active Directory

Pilih **File → Remote Queue Lab…**. Jika Windows tidak menemukan runtime MSMQ saat EXE dibuka, pilih **Yes** untuk masuk ke lab. Untuk selalu membuka simulasi, jalankan perintah berikut dari PowerShell di folder EXE.

~~~powershell
.\VitoExplorer.exe --remote-lab
~~~

Pastikan judul jendela bertanda **SIMULATION** dan ada panel **REMOTE QUEUE LAB**. Lab berjalan dalam proses terpisah, tanpa akses ke antrean Windows. Setiap server memiliki satu pesan JSON per queue. **New Window** berbagi data simulasi yang sama. Tutup seluruh jendela lab dan buka proses lab baru untuk mengulang dari awal.

| Server | Public | Private |
| --- | --- | --- |
| VE-EAST dan VE-WEST | test_orders | test_inbox |
| VE-EAST dan VE-WEST, transactional | test_billing | test_payments |

### Memindahkan pesan dari public ke private

1. Klik **VE-WEST** di panel Servers. Lepas centang **Read-only** di bawah jendela. Klik kanan **test_inbox → Check Remote Queue…**. Pastikan dialog menampilkan **Nontransactional** dan satu pesan. Centang **Enable writes for this queue** lalu **Apply**.
2. Lakukan hal yang sama pada **VE-EAST → test_orders**. Tulisan **Write** di samping nama menandai queue yang sudah diaktifkan.
3. Buka **test_orders**, pilih satu pesan, klik **Message → Move to…**, pilih **VE-WEST** dengan tujuan **test_inbox**. Periksa nama sumber, tujuan dan jumlah pesan sebelum **Confirm**.
4. Segarkan kedua daftar dengan **Refresh**. Sumber berubah dari 1 ke 0, tujuan dari 1 ke 2. Pesan yang baru masuk memiliki ID baru, sementara body JSON tetap memuat VE-EAST. Untuk arah sebaliknya pilih pesan ini di **test_inbox**, lalu pindahkan ke **test_orders**.
5. Aktifkan lagi **Read-only** untuk menghapus semua izin tulis VE pada koneksi itu. Untuk mencabut satu izin, klik kanan **Disable writes for this queue**.

### Skenario kegagalan yang dapat diulang

Mulai setiap skenario dengan proses lab baru. Pilihan gangguan hanya berlaku pada server yang dipilih. Pilih **Online** untuk memulihkan akses. Pesan yang sudah disalin tetap ada.

| Kondisi | Langkah dan hasil yang diharapkan |
| --- | --- |
| Bukti penerimaan hilang | Aktifkan kedua queue seperti langkah 1–2. Pada **VE-WEST** pilih **Lose move receipt**, lalu jalankan move dari **VE-EAST**. Setelah refresh, sumber tetap 1 dan tujuan 2. Periksa kedua queue sebelum mengulang agar tidak membuat duplikat. |
| AD putus | Pada **VE-EAST** pilih **AD offline**. Private tetap terdaftar. Buka **Queue → Open Queue by Name**, isi **test_orders**, hilangkan centang **Private queue**. Jalur langsung bisa membaca pesan. Properti direktori dan izin public tidak bisa diubah lewat alamat langsung. Di jaringan asli, jalur ini bergantung pada izin dan ketersediaan MSMQ. |
| Akses ditolak atau host mati | Pilih **Access denied** atau **Offline**. Daftar host tersebut tidak dapat dibaca. Periksa server kedua lalu pulihkan server pertama dengan **Online**. |
| Public queue baru | Lepas **Read-only** dan pilih **New Queue**, buat **test_demo**. Aktifkan tulis pada queue itu. Ubah label melalui **Properties**, kirim pesan, coba **Purge** lalu **Delete Queue**. Baca nama dan jumlah sebelum konfirmasi. |
| Transaksi dibatalkan | Pilih **Abort TX commit** di tujuan untuk menguji kegagalan seluruh seleksi sebelum commit. Ikuti skenario di bawah. |

Lab memodelkan nama, identitas queue, status koneksi dan penyimpanan pesan di memori. Ukuran di lab menghitung body dan extension. Perubahan DACL disimpan sebagai teks simulasi. Gunakan **Access denied** untuk memicu penolakan akses. Lab tidak mengevaluasi SID, replikasi AD, firewall, autentikasi Windows atau waktu pengiriman jaringan sesungguhnya. Fitur arsip dan proyek berbasis file tidak aktif di lab.

### Membuat dan mengelola private queue di lab

1. Pilih **VE-WEST** dan lepaskan centang **Read-only**. Pilih **Queue → Private Queue Administration…**. Ketik **test_cabang** tanpa nama host dan tanpa awalan PRIVATE$.
2. Centang **Create a new private queue** dan **Transactional**. Pilih **Review creation**. Periksa tujuan dan jenis queue, lalu pilih **Confirm**.
3. Klik kanan **test_cabang → Private Queue Administration…**. Centang **Read permissions (DACL)** jika ingin melihat izin, kemudian pilih **Read from host**. Dialog menampilkan identitas, jumlah pesan, label, kuota dan journal.
4. Untuk mengubah label, pilih **Enable changes for this review only**, edit label, lalu pilih **Review changes → Confirm**. Buka kembali dialog dan pastikan label baru terbaca. Setiap perubahan memerlukan pembacaan ulang. **Permissions** menyimpan DACL simulasi dalam format SDDL.
5. Coba pilih **AD offline** di VE-WEST dan baca kembali private queue. Pulihkan dengan **Online**. Setelah pengujian, buka kembali dialog, aktifkan perubahan, pilih **Delete queue** dan periksa nama serta jumlah pesan sebelum mengonfirmasi.

### Menguji move transactional dan rollback

Mulai proses lab baru atau gunakan queue contoh yang belum diubah. Pilih satu server pada satu waktu.

1. Aktifkan tulis untuk **VE-EAST → test_billing** (public) dan **VE-WEST → test_payments** (private) dengan cara yang sama seperti contoh nontransactional. Pastikan keduanya bertanda **Write (TX)**.
2. Pada **VE-EAST**, kirim satu pesan tambahan ke **test_billing**. Sumber sekarang berisi dua pesan dan tujuan berisi satu pesan. Catat ID pesan sumber.
3. Pada **VE-WEST**, pilih **Abort TX commit**. Kembali ke **VE-EAST**, buka **test_billing**, tekan **Ctrl+A** di tabel pesan, lalu pilih **Message → Move to… → VE-WEST test_payments**. Tinjau dan konfirmasi.
4. Segarkan kedua queue. Pembatalan harus mempertahankan dua ID sumber dan satu pesan awal di tujuan. Tidak ada salinan tambahan.
5. Ubah **VE-WEST** menjadi **Online**. Ulangi langkah pemindahan dan segarkan daftar. Sumber sekarang kosong, tujuan berisi tiga pesan. Dua pesan baru memiliki ID baru. Ulangi dengan arah sebaliknya menggunakan satu pesan untuk menguji private ke public.

## Menggunakan dua mesin Windows

### Administrasi private queue remote

Untuk private queue, API properti dan keamanan MSMQ perlu dijalankan di komputer pemilik. VE menggunakan perintah tetap melalui Windows OpenSSH. Jalur ini terpisah dari **Check Remote Queue** yang mengatur operasi pesan.

- Pada komputer pemilik, siapkan Windows OpenSSH Server yang sudah diotorisasi. Letakkan EXE versi yang sama pada **C:\ProgramData\VitoExplorer\VitoExplorer.exe** di direktori yang hanya boleh diubah administrator. VE tidak memasang layanan atau mengubah firewall.
- Pada komputer operator, gunakan Windows OpenSSH Client di System32. Nama akun Windows saat ini harus dapat masuk ke pemilik melalui autentikasi noninteraktif dengan hak MSMQ yang dibutuhkan. Verifikasi host key terlebih dahulu melalui prosedur organisasi. VE memeriksa host key secara ketat, mengabaikan konfigurasi SSH kustom, dan tidak meminta atau menyimpan password.
- Pilih **File → Add Computer**. Gunakan nama komputer Windows atau nama DNS lengkap yang dilaporkan pemilik, kemudian ikuti langkah administrasi private di atas. Jika host mengembalikan identitas lain, VE menolak operasi. Di Windows asli, penggantian DACL langsung memengaruhi akses. Periksa izin administrator sebelum menerapkan perubahan.
- Jika sambungan terputus sesudah permintaan dikirim, baca ulang queue sebelum mencoba lagi. Status terakhir mungkin belum diterima. Penghapusan queue juga menghapus pesan yang baru tiba setelah pemeriksaan terakhir.

### Move transactional dari sumber remote ke tujuan lokal

Jalankan VE **di komputer tujuan**. Buka komputer sumber melalui **File → Add Computer**, aktifkan kedua koneksi untuk penulisan, lalu gunakan **Check Remote Queue** pada sumber. Pilih pesan sumber dan gunakan **Move to…** dengan queue tujuan transactional lokal.

VE memakai satu transaksi MSDTC untuk menerima semua pesan yang dipilih di sumber dan mengirimkannya ke tujuan lokal. Dibutuhkan dukungan transactional remote receive, akses MSMQ, RPC dan MSDTC yang sesuai di kedua komputer. VE tidak mengubah kebijakan keamanan atau mengaktifkan DTC jaringan. Kegagalan sebelum commit membatalkan transaksi. Jika hasil commit tidak diketahui, periksa kedua queue dan status transaksi bersama administrator sebelum mengulang.

Pengiriman langsung ke tujuan remote bisa berakhir di outgoing queue lebih dahulu. Karena itu VE menolak move transactional dari lokal ke remote atau antar dua koneksi remote dari komputer ketiga. Jalankan VE di tujuan dan tarik pesan dari sumber. **Copy to…** tetap mempertahankan pesan asli. Penghapusan pesan satuan dan purge transactional remote tetap diblokir.

## Memeriksa pesan

Pilih komputer di **Servers**, lalu buka **Private Queues** atau grup lainnya. Semua koneksi dimulai dalam mode **Read-only**. Tambah host lewat **File → Add Computer**. Informasi yang tersedia bergantung pada izin Windows dan konfigurasi MSMQ. Klik kanan outgoing queue untuk melihat status pengiriman, jumlah dan ukuran pesan. Pada koneksi writable, dialog ini menyediakan pause dan resume.

- Gunakan **Queue → Open Queue by Name** untuk membuka private atau public queue yang diketahui namanya. Akses peek tetap mengikuti izin Windows. Klik queue untuk peek. Ctrl+klik atau klik tengah membuka tab baru. Ctrl+Tab berpindah tab, Ctrl+W menutupnya.
- Atur **Limit** dari 10 sampai 10.000 baris per halaman. Statistik dan daftar pesan memiliki kontrol **Refresh** terpisah. Waktu ditampilkan dalam UTC.
- Klik judul kolom untuk mengurutkan dan klik kanan untuk mengelompokkan. Isi filter di bawah judul, misalnya `order%paid` atau `>=1024` pada Body size. Ctrl+F membuka filter lanjutan. Filter dan urutan tabel berlaku pada halaman aktif. Gunakan **Search Queue** untuk menerapkan filter, urutan dan grup pada seluruh queue. **Previous** dan **Next** membaca ulang queue dan memakai batas halaman yang dipilih.
- Buka **View → Add/Remove Columns** untuk XPath, JSONPath atau regex seperti `re:order=([0-9]+)`. Simpan pengaturan dengan Ctrl+Shift+S. Nilai filter kolom tersimpan di profil Windows.
- Pilih pesan untuk melihat body dan extension. Klik ganda untuk properti dan editor. **View → Body Compression** mendukung GZip dan Deflate. Untuk NRBF, pembaca menampilkan header dan sebagian struktur record tanpa deserialisasi objek.

## Mengubah data

Lepas centang **Read-only** pada koneksi yang ingin ditulisi. Pada queue remote, pilih **Check Remote Queue…** untuk membaca tipe transaksi dan jumlah pesan, lalu centang **Enable writes for this queue → Apply**. Hak akses Windows tetap berlaku. Untuk operasi antarserver aktifkan kedua queue. Untuk administrasi private queue gunakan **Queue → Private Queue Administration…**. Periksa nama, jumlah pesan dan tujuan pada dialog konfirmasi.

- **Message → Move to Subqueue** memindahkan pesan dari antrean utama lokal ke subqueue dan mempertahankan Message ID. Panel **Subqueues** menampilkan subqueue yang ditemukan oleh MSMQ. **Return to Parent Queue** mengembalikan pesan dengan Message ID yang sama. **Open Subqueue** juga bisa membuka subqueue berdasarkan nama.
- **Distribute Selection** membagi seleksi secara bergilir ke queue bertipe sama. Untuk queue nontransactional, tujuan dapat berada di host lain jika MSMQ dapat memverifikasi identitasnya.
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

**Queue → Export Schema Set** menyimpan definisi queue dari daftar aktif. **Apply Schema Set** menampilkan perubahan dan meminta pengguna memilih definisi yang akan dibuat atau diperbarui. **File → Save Project** menyimpan urutan komputer, grup dan nama tab antrean. **Custom Folders** mengelompokkan queue dengan filter nama.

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

### Repo Guard

The Windows MSMQ workflow also runs Repo Guard on Ubuntu for pull requests,
pushes to main, version tags and manual runs. A release needs both jobs.
The pinned cargo-audit binary checks Cargo.lock against RustSec. The adapter
uses policy levels (high for any vulnerability, info for advisories about
maintenance), not CVSS scores. All findings and audit failures block this job.
The report exists only in a temporary Git object on the runner. No bot push,
model credentials or code scanning upload is required.

For the local egui_dock patch and upgrade instructions see
[vendor/egui_dock/LOCAL.md](vendor/egui_dock/LOCAL.md).
