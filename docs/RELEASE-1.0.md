# VitoExplorer VE 1.0.0

[Unduh satu EXE Windows x64](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v1.0.0/VitoExplorer.exe) · [Panduan koneksi](../README.md) · [Bukti pengujian](FEATURES.md)

## Mencoba tanpa server tambahan

Jalankan di PowerShell dari direktori EXE.

~~~powershell
.\VitoExplorer.exe --lab-check | Out-String
$LASTEXITCODE
~~~

Hasil yang diharapkan adalah 18 baris PASS dan kode keluar 0. **Tools → Run All Scenarios** menjalankan rangkaian yang sama dengan data baru dan terisolasi. Untuk mencoba manual, buka **File → Remote Queue Lab…** dan pilih gangguan pada server. Data simulasi ada di memori.

| Kasus | Yang perlu diamati |
| --- | --- |
| Private dan public | Periksa akses baca, penolakan akses, inventaris, pemulihan koneksi dan replikasi direktori yang terlambat. |
| Administrasi private | Versi protokol berbeda harus ditolak. Jika balasan hilang, periksa keadaan pemilik sebelum mencoba lagi. |
| Move transactional | Saat DTC gagal sebelum commit, sumber tetap utuh. Saat balasan hilang sesudah commit, periksa kedua sisi sebelum mengulangi operasi. |
| Beban simulasi | 30 host logis, 1.020 queue, produsen dan konsumen bergantian. Angka ini tidak mengukur kapasitas jaringan. |

## Pengamanan operasional

- Aktifkan **Production** di Tools. Profil kembali read-only ketika proteksi diaktifkan. Ketik nama host untuk membuka akses tulis. Kontrol ini melengkapi ACL Windows.
- Opsi backup pada konfirmasi purge atau penghapusan queue biasa menyimpan pesan ke file baru dan memeriksa ulang checksum serta ID. Lindungi file karena berisi data pesan. Hentikan produsen dan konsumen sebelum menghapus queue. Pesan bisa masuk setelah pemeriksaan terakhir. Opsi ini tidak mencakup helper administrasi private atau lab.
- **Disconnect stalled read** tersedia sekali per sesi setelah 15 detik untuk pembacaan yang mendukungnya. Hasil lama diabaikan dan koneksi dibuka kembali read-only. Windows masih dapat menyelesaikan panggilan lama.
- Profil, log operasi operations.jsonl dan laporan terakhir last-panic.txt memakai direktori %LOCALAPPDATA%\VitoExplorer. Log operasi dapat memuat nama host dan queue. Batasi akses ke direktori ini. Pencatatan lokal bisa gagal dan tidak menjamin kelengkapan audit.
- Monitor menampilkan 60 sampel terakhir. Perubahan ID hanya diukur saat dua halaman pertama mencakup seluruh queue. Pesan yang datang dan pergi di antara sampel dapat terlewat. Umur pesan mengacu pada halaman yang dimuat. Indikator kuota menggunakan data diagnostik terakhir.

## Batas dukungan dan pekerjaan berikut

| Dapat dilanjutkan tanpa server lain | Memerlukan lingkungan atau bahan tambahan |
| --- | --- |
| Rotasi log, ekspor audit tersaring, dan pengaturan retensi | Uji OpenSSH, ACL pemilik private dan autentikasi Windows di dua host nyata |
| Pemulihan posisi panel lintas monitor dan sesi | Uji visual multi-DPI, drag-and-drop dan pemulihan setelah crash di desktop Windows interaktif |
| Deteksi duplikat lintas halaman selain pembandingan dua pesan | Validasi kompatibilitas .mq Cogin dengan contoh sah atau spesifikasi |
| Uji stabilitas berkala dan pengukuran memori di runner | Public queue AD lintas mesin, replikasi direktori dan transaksi MSDTC jaringan |
| Verifikasi unduhan otomatis dari dalam aplikasi | Penandatanganan Authenticode dengan identitas penerbit |

Untuk **move transactional lintas host**, jalankan VE di komputer tujuan lalu tarik dari sumber remote melalui MSDTC. Pengiriman atomik dari komputer ketiga ke dua server remote tidak didukung. Untuk administrasi private, pemilik perlu menjalankan EXE versi sama melalui Windows OpenSSH sesuai petunjuk README. Pengujian melalui nama komputer sendiri dan simulasi tidak membuktikan konfigurasi jaringan, firewall, domain atau hak akses di mesin lain.
