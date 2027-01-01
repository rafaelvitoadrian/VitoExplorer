# Uji laptop Windows · VitoExplorer VE v1.1.1

[Unduh EXE x64](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v1.1.1/VitoExplorer.exe) · [Rilis dan SHA-256](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v1.1.1) · [Prompt ChatGPT Desktop](PROMPT-1.1.md)

**Mulai dari A dan B.** Jika Anda hanya punya akses ke server produksi, batasi pengujian pada A, B dan C. Jalankan D–H hanya dalam lingkungan pengujian yang disetujui. Jangan menonaktifkan antivirus, SmartScreen atau kebijakan organisasi.

Untuk uji cepat, selesaikan A01–A05 dahulu. Fokus versi ini pada perubahan mesin font dan panel docking. Catat resolusi, skala layar, tema dan apakah ada monitor kedua. Jika A01 gagal, hentikan pengujian dan simpan pesan galat yang sudah disamarkan.

## A · EXE dan lab tanpa MSMQ

- [ ] A01 Unduh ke folder lokal baru. Jalankan blok PowerShell berikut dari folder itu dengan akun biasa. Blok ini memeriksa integritas, nomor versi dan lab internal, tanpa memakai queue Windows.

~~~powershell
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path '.\VitoExplorer.exe').Path
$expected = (Read-Host 'Tempel 64 digit SHA-256 dari catatan rilis v1.1.1 di GitHub').Trim()
if ($expected -notmatch '^[0-9a-f]{64}$') { throw 'Format SHA-256 salah' }
if ((Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash -ne $expected) {
    throw 'SHA-256 berbeda. Jangan menjalankan EXE.'
}
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne '1.1.1') {
    throw 'Versi EXE berbeda'
}
$log = Join-Path $env:TEMP ("VE-lab-" + [guid]::NewGuid().ToString('N') + ".txt")
$p = Start-Process -FilePath $exe -ArgumentList '--lab-check' -RedirectStandardOutput $log -Wait -PassThru
$lines = Get-Content -LiteralPath $log
$lines
if ($p.ExitCode -ne 0 -or @($lines | Where-Object { $_ -like 'PASS*' }).Count -ne 20 -or ($lines -match '^FAIL')) {
    throw "Lab gagal. Lihat $log"
}
"PASS 20/20"
~~~

- [ ] A02 Buka simulasi dengan `.\VitoExplorer.exe --remote-lab`. Pastikan ada tulisan **SIMULATION**, VE-EAST dan VE-WEST. Ulangi **Tools → Run All Scenarios**. Harus ada 20 PASS.
- [ ] A03 Opsional, jalankan `.\VitoExplorer.exe --lab-soak 60 | Out-String`. Tunggu satu menit. Harapkan keterangan jumlah putaran dan `$LASTEXITCODE` 0. Ini menguji pengulangan simulasi, bukan kestabilan jaringan atau GUI berjam-jam.

- [ ] A04 Dalam SIMULATION, buka daftar pesan dan detail. Kecilkan jendela hingga batas minimum lalu maksimalkan. Geser pembatas vertikal dan horizontal yang tersedia. Pindahkan tab dan kembalikan. Pastikan arah kursor benar, panel mengikuti gerakan dan isi tab sesuai pilihan setelah berpindah. Coba tema terang dan gelap. Jika ada monitor berbeda DPI, pindahkan jendela di antara keduanya dan cek posisi klik.
- [ ] A05 Di lab, gunakan pesan dummy berisi `Uji café – Ω 123`. Periksa label dan body, seleksi serta salin teks ke editor lokal. Bandingkan karakter, catat glyph hilang terpisah dari perubahan isi. Periksa fokus kolom pencarian dan pastikan mengetik tidak memicu pintasan operasi pesan. Tutup dialog dengan Esc dan pastikan tidak ada perubahan tak disengaja.

## B · Gangguan dan keamanan di lab

Gunakan proses lab baru untuk tiap kasus. Uji tulis menggunakan **Check Remote Queue** pada kedua queue simulasi yang relevan. [Langkah lab terperinci](../README.md#mencoba-dua-server-tanpa-active-directory).

- [ ] B01 **Reader**, **Access denied**, **Offline**, **Slow**. Pastikan tidak terjadi perubahan saat akses ditolak. Kembali **Online**, refresh dan periksa pemulihan inventaris.
- [ ] B02 **AD offline** dan **AD replication lag**. Bandingkan discovery dan pembukaan melalui nama. Periksa daftar setelah kembali Online.
- [ ] B03 **Owner version mismatch** harus menolak administrasi. Untuk **Owner reply lost**, baca keadaan queue sebelum mencoba lagi.
- [ ] B04 Pada dua queue transactional uji **DTC down** dan **Abort TX commit**. ID sumber dan jumlah tujuan tetap. Pada **Lost commit reply** periksa kedua sisi. Jangan ulangi transaksi yang hasilnya belum diketahui.
- [ ] B05 **Tools → Production** mengunci kembali koneksi. Nama host salah tidak membuka akses. Pastikan tombol operasi tulis tetap terkunci setelah membatalkan.
- [ ] B06 Bandingkan **Tools → Server Dashboard** dengan daftar masing-masing host. Segarkan sebelum membandingkan. Amati tanda perubahan hitungan dan galat akses.

## C · Pemeriksaan laptop dan discovery read-only

- [ ] C01 Periksa prasyarat tanpa mengubah service atau konfigurasi. Tidak munculnya modul PowerShell MSMQ tidak serta-merta berarti runtime tidak tersedia.

~~~powershell
Get-CimInstance Win32_OperatingSystem | Select-Object Caption, Version, OSArchitecture
Get-CimInstance Win32_ComputerSystem | Select-Object PartOfDomain
Get-Service MSMQ, MSDTC -ErrorAction SilentlyContinue | Select-Object Name, Status
Test-Path "$env:SystemRoot\System32\mqrt.dll"
Get-Module -ListAvailable MSMQ | Select-Object Name, Version
Get-Command ssh.exe -ErrorAction SilentlyContinue | Select-Object Name, Version
~~~

- [ ] C02 Jalankan EXE tanpa argumen. Pastikan **Read-only** aktif. Bila runtime tidak tersedia, gunakan lab saja. Jangan memasang fitur Windows tanpa izin.
- [ ] C03 Tambah hanya hostname atau FQDN yang sudah diizinkan. Bandingkan **metadata inventaris** private, public, system, outgoing, journal, dead-letter dan transactional dead-letter dengan Computer Management bila tersedia. Jangan membuka pesan produksi, mengubah izin atau menjalankan scan isi.
- [ ] C04 Catat perbedaan antara queue kosong, discovery AD tidak tersedia, akses ditolak dan server tidak terjangkau. Jangan memutus jaringan untuk memicu kesalahan.
- [ ] C05 Di **Server groups**, coba jalur QA/East dan QA/West serta perubahan urutan dengan pegangan. Jangan simpan nama internal ke file yang dibagikan. Gunakan hanya host uji untuk menyimpan project dan memulihkan tab.

## D · Batas izin dan fixture

- [ ] D01 Tentukan secara eksplisit mesin uji yang boleh ditulisi. Jika hanya ada produksi, hentikan tes tulis. Pastikan tidak ada produsen atau konsumen lain. Buat ID sesi dengan `$run = [guid]::NewGuid().ToString('N').Substring(0,12)`.
- [ ] D02 Gunakan nama `test_ve_<run>_a`, `_b`, `_c` untuk tiga private nontransactional dan `_txa`, `_txb`, `_txc` untuk private transactional. Opsional buat public `_pub` dan `_pubtx` di domain uji yang diizinkan. Gunakan awalan lengkap yang sama untuk tiap nama. Jika nama sudah ada, buat ID baru.
- [ ] D03 Catat host, path, format name dan identitas unik jika tersedia, tipe dan waktu pembuatan. Hanya objek baru milik sesi yang boleh dipakai. Jika identitas berubah atau ada pesan asing, hentikan. Periksa konfirmasi sebelum setiap penghapusan atau pemindahan.
- [ ] D04 Uji edit label, quota dan journal lalu baca ulang. Lihat izin tanpa mengubah ACL. Periksa profil dengan separator `_` dan ambang 3 pesan. Kembalikan preferensi sebelumnya setelah tes.

## E · Pesan, saldo dan integritas

- [ ] E01 Kirim enam pesan JSON dengan nomor urut berbeda ke A. Contoh `{"id":"<run>-01","status":"new"}`. Isi **Message properties** dengan Correlation ID `0123456789ABCDEF0123456789ABCDEF01234567`, AppSpecific 42 dan extension UTF-8 `test-é`. Verifikasi Label, ID, waktu, prioritas, extension dan body setelah refresh.
- [ ] E02 Peek dua kali. Jumlah tetap enam. Pilih **Message → Equalize Queue Counts…**, pilih A, B, C. Tinjau rencana 6/0/0 menjadi 2/2/2. Batalkan dahulu dan pastikan tidak ada perubahan. Tinjau lagi lalu konfirmasikan. Periksa keenam nomor urut ada tepat sekali. Jangan gunakan **Distribute Selection** untuk tes ini.
- [ ] E03 Ulangi dengan TXA/TXB/TXC. Pada uji terpisah tambahkan pesan dummy melalui jendela lain setelah review dan sebelum konfirmasi. Rencana lama harus ditolak. Jangan lanjut jika status commit tidak pasti.
- [ ] E04 Copy satu pesan dari A ke B. Sumber tetap, tujuan bertambah satu. **Tools → Search Servers / Duplicates…** harus menemukan kecocokan saat memilih A dan B. Cari juga Correlation ID. Hitungan tidak boleh berubah akibat scan.
- [ ] E05 Move, Ctrl+drag untuk copy, multi-select, edit dengan Keep original dan resend. Catat sumber, tujuan, ID, body, extension dan waktu sebelum/sesudah. Coba alur antarjendela pada data dummy. Periksa konfirmasi sebelum perubahan.
- [ ] E06 Uji teks UTF-8, UTF-16 LE/BE, emoji, XML, JSON, hex dan body kosong. Jika ada fixture NRBF aman, hanya periksa struktur statis. Jangan menjalankan deserialisasi.
- [ ] E07 Buat 25 pesan kecil di queue uji kosong dengan limit 10. Uji menu header **Filter by value**, grup AND/OR, urutan angka, kolom XPath/JSONPath, **Search all pages in this order…** dan **Clear all filters**. Bandingkan hasil pencarian global dengan dataset. Maksimal 100 pesan kecil per batch.

## F · Project, file dan pemulihan

- [ ] F01 Coba **View → Preferences** pada 100%, 125% dan 150%. Uji tema, viewer body dan extension, simpan dua view lalu **Join columns**. Pastikan kolom gabungan tetap terlihat setelah menyimpan sebagai view baru.
- [ ] F02 Buat folder dengan aturan `@Private|!archive`, tambahkan antrean manual. Simpan dan buka project. Jika diizinkan, simpan snapshot **Set Startup Project** dari komputer lokal. Buka ulang. Host remote menunggu dipilih, tab sesuai nama, akses tetap read-only. Jangan menimpa startup project milik pengguna tanpa izin.
- [ ] F03 Filter daftar hingga hanya fixture terlihat. Ekspor schema set. Coba duplikasi dan rename menjadi nama test baru, tinjau diff dan batalkan. Terapkan hanya untuk fixture baru yang disetujui. Jangan menyertakan definisi lain.
- [ ] F04 Ekspor/impor .ve, CSV dan body dummy. Untuk backup .vebackup gunakan file baru. Uji **Cancel**, kemudian dengan izin eksplisit lakukan backup terverifikasi, purge dan restore. Bandingkan multiset payload dan extension, bukan hanya jumlah. ID dan waktu pengiriman dapat berubah.
- [ ] F05 Catat penggunaan RAM, CPU dan respons UI selama 30–60 menit bila memungkinkan. Jangan menyimpulkan kebocoran memori dari satu sampel. Periksa log lokal tanpa menyalin isi sensitif.

## G · Opsional bila ada server uji tambahan

| ID | Jalur | Harapan |
|---|---|---|
| G01 | Private ↔ public pada host yang sama | Uji copy dan move untuk tipe transaksi yang sama. AD diperlukan untuk public. |
| G02 | Remote private/public ↔ lokal nontransactional | Verifikasi ID, body, jumlah dan izin di kedua sisi. Jika hasil tidak pasti, periksa duplikat. |
| G03 | Remote transactional → lokal transactional | Jalankan VE di tujuan. Perlu MSDTC jaringan dan izin receive. Pastikan seluruh pilihan berpindah bersama. |
| G04 | Remote transactional → remote lain dari mesin ketiga | Operasi atomik yang tidak didukung harus ditolak tanpa perubahan. |
| G05 | Private Queue Administration | Hanya jika Windows OpenSSH dan EXE versi sama sudah tersedia di pemilik. Periksa host key sesuai kebijakan. Jangan mengubah konfigurasi. |
| G06 | Public AD remote | Cek discovery, pembuatan, pembacaan properti dan replikasi memakai fixture baru. Catat latensi. |

## H · Penutupan dan bukti

- [ ] H01 Kembalikan read-only. Cocokkan setiap fixture dengan daftar awal. Tampilkan nama dan jumlah sebelum meminta izin cleanup. Hapus hanya fixture yang masih dapat diidentifikasi dan disetujui. Laporkan sisa fixture tanpa menghapus bila ragu.
- [ ] H02 Catat per ID hasil PASS, FAIL, BLOCKED, NOT TESTED atau UNSUPPORTED, hasil aktual, harapan, langkah reproduksi dan HRESULT bila ada. Bedakan hasil lab dari hasil Windows asli.
- [ ] H03 Samarkan nama mesin/domain, akun, IP, SID, path internal, ID pesan, isi pesan, kredensial dan tangkapan layar. Bagikan hanya ringkasan serta laporan bug yang sudah ditinjau. Jangan kirim backup atau log mentah.
