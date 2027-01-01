# VitoExplorer VE — inventaris MSMQ dan kriteria penerimaan

**VitoExplorer VE untuk Microsoft Message Queuing di Windows x64.** Tabel memuat persyaratan dan usulan. Rincian pengujian versi awal tersedia di [hasil verifikasi Windows](#hasil-verifikasi-windows). Catatan fase di bawah merekam kondisi pada saat masing-masing fase dikerjakan.

Lihat bagian v1.1.1 di akhir dokumen untuk hasil terbaru.

## Cara membaca hasil riset

- **U** merujuk pada spesifikasi pemilik proyek dalam permintaan Fase 0. P0 adalah alur utama dan keselamatan data, P1 adalah alur lanjutan, P2 adalah pengujian beban dan inspeksi format khusus. Prioritas untuk rincian tambahan yang ditemukan saat riset merupakan usulan, bukan penambahan otomatis ke ruang lingkup minimum.
- **Cogin** merujuk pada dokumentasi QueueExplorer 5.x, artikel dan gambar resmi yang ditautkan per baris. Bukti tersebut berlaku pada konteks sumbernya. Label Inggris dipakai untuk penelusuran. **MS** merujuk pada kontrak MSMQ Microsoft. **VE** menandai keputusan rancangan yang diajukan.
- **BELUM TERVERIFIKASI** berarti sumber belum cukup, bertentangan, atau memerlukan pembuktian di Windows. Kesetaraan setiap entri dengan aplikasi yang dipasang dari unggahan, termasuk urutan menu, lokalisasi, perbedaan edisi, dialog bersyarat dan keadaan aktif/nonaktif, **BELUM TERVERIFIKASI**. Inventaris ini mencakup antarmuka MSMQ yang bisa ditelusuri ke sumber publik.
- **Bukti berkas** — REA CLI 7.1.0, operasi `inspect_artifact`, penyedia `rea-artifact-graph`, mengenali `QueueExplorerInstaller (1).exe` sebagai `dotnet-assembly` (71.024 byte menurut sistem berkas). SHA-256 `1a63048109adaf91ae762534363c642ef2a9797d9c9f570cea09cb25c4cd0325`. ID bukti `ev_fa2d55f3593c803920267651b333cb19c2b0ae5f006e0ae5124f769d82e91c8b`. Pembacaan teks UTF-16 statis terpisah menemukan nama QueueExplorerInstaller dan referensi unduhan QueueExplorer.exe. Versi produk akhir **BELUM TERVERIFIKASI**. Installer tidak dijalankan. Inventaris UI bersumber dari publikasi vendor.

## Peta fitur minimum

| ID | Prioritas | Perilaku yang dituju di VE dan batas bukti | Sumber |
|---|---|---|---|
| F01 | P0 | Komputer lokal dan remote melalui MSMQ langsung. Tampilkan status koneksi, nama alternatif, kegagalan akses dan host tak terjangkau. | U · [Koneksi][conn] · [MSMQ][direct] |
| F02 | P0 | Tree per komputer untuk private, public bila integrasi Active Directory tersedia, dan system queues. Bedakan cabang tak tersedia, kosong dan gagal dibaca. | U · [Queue][queues] · [MS direktori][ad] · [MS private][private] |
| F03 | P0 | Tampilkan journal tiap queue, journal komputer, dead-letter biasa dan transactional dead-letter secara terpisah. Tampilkan tujuan asal dan class bila tersedia. Batasi tindakan menurut jenis queue. | U · [Inspeksi][browse] · [MS journal][journal] · [MS DLQ][dlq] |
| F04 | P0 | Jumlah pesan dan total byte pesan per queue, ukuran body per baris, refresh manual dan periodik. Tampilkan waktu sampel dan kesalahan. Letak kolom total byte di Cogin **BELUM TERVERIFIKASI**. | U · [Refresh][refresh] · [Gambar MSMQ][shot] · [MS jumlah][count] · [MS byte][bytes] |
| F05 | P0 | Peek tanpa konsumsi. Halaman progresif dan tabel virtual untuk lebih dari 100.000 pesan. Cogin mendokumentasikan Top 10/100/1000/10000 dan Show all. Paging dan batas kinerja pada skala itu **BELUM TERVERIFIKASI**. | U · [Fitur][features] · [Inspeksi][browse] · [MS cursor][peek] |
| F06 | P0 | Properti pesan meliputi ID, korelasi, label, prioritas, delivery, waktu kirim/tiba, tipe body, extension, AppSpecific, transaksi, acknowledgement, journaling, batas waktu, asal dan tujuan bila tersedia. | U · [Inspeksi][browse] · [MS properti][msgprops] |
| F07 | P0 | Body dan extension dalam Text, XML, JSON dan Hex. VE menyediakan UTF-8, UTF-16LE/BE, deteksi BOM dan pemilihan manual. Daftar encoding lengkap Cogin **BELUM TERVERIFIKASI**. Pertahankan byte asli saat decoding atau parsing gagal. | U · [Viewer][viewer] · [Gambar MSMQ][shot] |
| F08 | P0 | Buat queue private/public dengan pilihan transactional. Lihat dan ubah properti yang didukung. Tipe transaksi ditentukan saat pembuatan. Tampilkan alasan jika aksi remote atau system tidak didukung. | U · [Queue][queues] · [Schema][schema] · [MS baca][getq] · [MS ubah][setq] |
| F09 | P0 | Hapus queue beserta isi atau purge seluruh isi sambil mempertahankan definisi. Bedakan dari hapus pesan terpilih. | U · [Hapus][delete] · [MS purge][purge] |
| F10 | P0 | Buat dan kirim pesan dari teks atau file dengan pilihan encoding dan tujuan. Tolak tujuan yang tipenya belum pasti. | U · [Pesan][messages] · [MS kirim][send] |
| F11 | P0 | Multi-select, copy, cut/paste, hapus terpilih, drag and drop. Simpan identitas setiap pesan. Cut hanya menandai sampai ada tujuan dan konfirmasi. | U · [Pesan][messages] · [Pindah][move] · [MS lookup][lookup] |
| F12 | P0 | Pindah atomik untuk queue transactional yang memenuhi syarat. Lihat matriks keputusan di bawah. Atomisitas perpindahan fisik Cogin **BELUM TERVERIFIKASI**. | U · [Pindah][move] · [MS transaksi][tx] · [MS move][submove] |
| F13 | P0 | Read-only per koneksi, konfirmasi tindakan destruktif dan ringkasan properti yang akan berubah. Cogin mendokumentasikan read-only global lewat registry atau parameter proses. Cakupan per koneksi di Cogin **BELUM TERVERIFIKASI**. | U · [Read-only][ro] · [Hapus][delete] · [Batas MSMQ][limits] |
| F14 | P1 | Edit salinan, pilih tujuan, kirim ulang dengan opsi menyimpan asli. Mengganti asli mengikuti aturan move, termasuk pembatalan. | U · [Editor][viewer] · [MS kirim][send] |
| F15 | P1 | Simpan/muat satu atau banyak pesan lengkap, termasuk byte body, label dan extension. VE mengusulkan format berversi dengan validasi panjang dan integritas. Kompatibilitas format internal .mq milik Cogin **BELUM TERVERIFIKASI**. | U · [Ekspor][export] · [Backup][backup] |
| F16 | P1 | Simpan/muat definisi queue secara terpisah dari isi. Perlihatkan perbedaan baru, berubah, sama dan hanya ada di tujuan. Pilih perubahan, tinjau, konfirmasi, lalu terapkan. Jangan hapus objek yang tak ada di file. | U · [Schema][schema] · [Perbandingan MSMQ][mmc] |
| F17 | P1 | Cari, urutkan, filter per kolom dan gabungkan kondisi. Nyatakan cakupan halaman dimuat atau pemindaian penuh yang bisa dibatalkan. Urutan tampilan tidak mengubah urutan konsumsi. | U · [Filter][filter] · [Fitur][features] |
| F18 | P1 | Kolom XPath/JSONPath dari body, extension atau label, uji ekspresi dengan sampel, tipe nilai teks/bilangan, urutkan dan filter. Dialek dan cakupan XPath/JSONPath VE **BELUM TERVERIFIKASI**. | U · [Kolom][columns] |
| F19 | P1 | Baca izin dan ubah DACL queue jika diizinkan. Tampilkan principal, hak dan perbedaan sebelum simpan. Panduan Cogin mengarahkan perubahan keamanan ke MMC. Ini kebutuhan khusus VE. | U · [Queue][queues] · [MS baca ACL][getacl] · [MS ubah ACL][setacl] |
| F20 | P2 | Mass send untuk uji beban. Hitung total pesan, atur jumlah salinan dan jeda, tunjukkan progres, pembatalan dan hasil parsial. | U · [Bulk Paste][bulk] |
| F21 | P2 | Indikasi .NET BinaryFormatter/NRBF hanya-baca. Labeli sebagai dugaan, tampilkan byte dan metadata terbatas. Larang pemuatan assembly, aktivasi tipe dan deserialisasi yang dapat menjalankan kode. | U · [MS risiko BinaryFormatter][bf] · [Viewer Cogin][viewer] |

## Layout, navigasi dan toolbar

| ID | Prioritas | Temuan referensi | Sumber |
|---|---|---|---|
| L01 | P0 | Panel Servers di kiri, kelompok dan queue di bawah komputer. Pilih kelompok untuk menampilkan tabel queue di kanan, pilih queue untuk menampilkan tabel pesan. Panel bisa dipindah atau disembunyikan. | [Jendela][window] · [Queue][queues] |
| L02 | P0 | Toolbar pesan di atas tabel. Tampak Refresh, interval, Limit, kolom, filter dan pemilih View. Baris memuat Msg #, Label, Body size, Sent Time, Priority dan Id. | [Gambar MSMQ][shot] |
| L03 | P0 | Pratinjau read-only di bawah tabel, tab body dan extension, pilihan viewer dan pretty formatting. Status menampilkan sifat transactional, jumlah terpilih, total dan waktu pemuatan. | [Gambar MSMQ][shot] · [Viewer][viewer] |
| L04 | P0 | Refresh daftar queue dan pesan secara terpisah, interval dari toolbar, penanda sementara saat data berubah. | [Refresh][refresh] · [Gambar MSMQ][shot] |
| L05 | P1 | Tab dapat dibuka lewat toolbar, klik tengah atau Ctrl+klik pada tree dan klik ganda pada daftar queue. Hover saat drag mengalihkan tab. | [Tab][tabs] |
| L06 | P1 | Baris filter di bawah header, filter otomatis menurut tipe data di pojok header, indikator filter di bawah tabel. | [Filter][filter] |
| L07 | P2 | Kelompok komputer bertingkat, drag untuk menata ulang, pembukaan koneksi saat ekspansi, pengelompokan nama queue dengan pemisah dan jumlah agregat. | [Grup][groups] · [Nama serupa][grouping] |

**Usulan layout VE (U, L01–L06).** P0 memakai bilah koneksi dengan indikator izin, tree yang dapat dilipat, tabel virtual di tengah dan inspektur di kanan yang dapat dipindahkan. Pesan kesalahan atau data kedaluwarsa melekat pada panel terkait. P1 menambah ruang kerja bertab serta editor filter. Identitas visual, ikon dan komposisi VE dirancang mandiri.

## Menu utama

| ID | Prioritas | Menu dan aksi yang ditemukan | Sumber |
|---|---|---|---|
| M01 | P0 | File → Add computer. | [Koneksi][conn] |
| M02 | P1 | File → Export Bodies, New Tab, Close Tab. Gambar lain memuat perintah tab di View. Lokasi akhirnya **BELUM TERVERIFIKASI**. | [Pesan][messages] · [Tab][tabs] · [Menu View][viewpic] |
| M03 | P2 | File → New Group, Load Project, Save Project. Proyek berisi susunan komputer/grup. | [Grup][groups] |
| M04 | P0 | Queue → New Queue, Delete Queue, Purge, Properties, Refresh. | [Queue][queues] |
| M05 | P1 | Queue → Export to CSV untuk daftar queue terpilih. | [Queue][queues] |
| M06 | P0 | Message → New message, View/Edit (lihat), Cut, Copy, Paste, Delete. Refresh tersedia di toolbar dan menu konteks. | [Pesan][messages] · [Viewer][viewer] · [Gambar MSMQ][shot] |
| M07 | P1 | Message → View/Edit (ubah), Save, Load messages, ekspor/impor CSV. Hierarki submenu persis **BELUM TERVERIFIKASI**. | [Pesan][messages] · [Viewer][viewer] |
| M08 | P1 | View → Add/Remove columns, Filter messages atau Filter Editor, Select View, Save as New View, Manage Views. Penamaan filter berbeda antar sumber. | [Kolom][columns] · [Filter][filter] · [Menu View][viewpic] |
| M09 | P2 | View → New Window, Preferences, Body compression. | [Menu View][viewpic] · [Preferensi][prefs] · [Kompresi][compress] |
| M10 | P2 | Help tampak di bilah menu. Isi dan shortcut **BELUM TERVERIFIKASI**. | [Gambar MSMQ][shot] |
| M11 | P2 | Bulk Paste tersedia dari menu dan toolbar. Induk menu **BELUM TERVERIFIKASI**. | [Bulk Paste][bulk] |

## Menu konteks dan gestur

| ID | Prioritas | Sasaran dan perintah | Sumber |
|---|---|---|---|
| C01 | P0 | Tree koneksi → Add computer. Penutupan koneksi dari tree tercatat historis. Label saat ini **BELUM TERVERIFIKASI**. | [Koneksi][conn] · [Riwayat 4.5.9][history] |
| C02 | P0 | Node private/public → New Queue. Queue → Properties, Purge, Delete Queue, Refresh. Ketersediaan setiap perintah bergantung jenis queue dan izin. | [Queue][queues] · [Hapus][delete] |
| C03 | P0 | Tabel pesan → View/Edit, New Message, Cut, Copy, Delete, Select All, Refresh, Body Encoding, Extension Encoding. Paste tersedia untuk tujuan yang mendukung pengiriman. Daftar encoding **BELUM TERVERIFIKASI**. | [Gambar MSMQ][shot] · [Pesan][messages] |
| C04 | P0 | Drag ke queue yang terlihat untuk move, tahan Ctrl untuk copy. Referensi mendukung lintas jendela. VE mengecek tujuan sebelum mengizinkan drop. | [Pesan][messages] · [Pindah][move] |
| C05 | P1 | Pesan → Load, Save, Import Bodies from Files, Export Bodies, Import from CSV, Export to CSV, Add/Remove Columns. | [Gambar MSMQ][shot] · [Ekspor][export] |
| C06 | P1 | Header kolom → Filter editor, Group by. Klik header mengurutkan. | [Filter][filter] · [Riwayat][history] · [Pesan][messages] |
| C07 | P1 | Tree/daftar queue → Export schema, Copy schema, Import schema, Paste schema. Ctrl+C/V bergantung fokus. | [Schema][schema] |
| C08 | P1 | Tree → Open in New Tab. Tab → Close, Close All, Close All But This. | [Tab][tabs] |
| C09 | P2 | Pesan → Subqueue Move, Send to back, Body Compression. Requeue dari journal/DLQ terdokumentasi, posisi perintahnya **BELUM TERVERIFIKASI**. | [Gambar MSMQ][shot] · [Pesan][messages] · [Pindah][move] |
| C10 | P2 | Tree → New Group. Custom folders → Add custom folder, Properties, drag queue ke folder, pola include/exclude. Posisi Remove computer/group **BELUM TERVERIFIKASI**. | [Grup][groups] · [Folder][folders] |
| C11 | P2 | Pilih beberapa queue dalam kelompok → Load Balance Messages (Pro). | [Penyaluran][balance] |

## Shortcut Windows

| ID | Prioritas | Fokus | Tombol dan hasil | Sumber |
|---|---|---|---|---|
| K01 | P0 | Queue | Ctrl+Q buat, Alt+Enter properti, Enter buka pesan, F5 refresh. | [Keyboard][keys] |
| K02 | P0 | Queue | Delete hapus queue, Ctrl+G purge. Keduanya harus melewati konfirmasi VE. | U · [Keyboard][keys] |
| K03 | P0 | Pesan | Enter atau klik ganda buka detail, Insert buat, Delete hapus, F5 refresh, Ctrl+A pilih semua dalam cakupan yang ditampilkan. | [Keyboard][keys] · [Viewer][viewer] · [Gambar MSMQ][shot] |
| K04 | P0 | Pesan | Ctrl+C salin, Ctrl+X potong, Ctrl+V tempel. Saat teks dipilih di preview, Ctrl+C menyalin teks menurut riwayat versi. | [Keyboard][keys] · [Riwayat 3.2.1][history] |
| K05 | P1 | Pesan | Ctrl+S simpan, Ctrl+L muat. Ctrl+F membuka pencarian menurut riwayat 4.4.6, status 5.x **BELUM TERVERIFIKASI**. | [Keyboard][keys] · [Riwayat][history] |
| K06 | P1 | Tree/daftar queue | Ctrl+C salin definisi, Ctrl+V tempel definisi untuk ditinjau. | [Schema][schema] |
| K07 | P1 | Tab | Ctrl+T buka, Ctrl+W tutup, Ctrl+Tab berikutnya, Ctrl+Shift+Tab sebelumnya. | [Keyboard][keys] · [Tab][tabs] |
| K08 | P1 | View | Ctrl+Shift+S simpan, Ctrl+Shift+V pilih tampilan. | [Keyboard][keys] · [Tampilan][views] |
| K09 | P2 | Umum | Ctrl+N jendela baru. | [Keyboard][keys] |

## Dialog dan panel penyuntingan

| ID | Prioritas | Kontrol dan perilaku | Sumber |
|---|---|---|---|
| D01 | P0 | Connect/Edit connection — komputer, pengguna saat ini, nama tampilan, Save, Save & Connect atau Cancel sesuai konteks. VE menambah mode read-only per koneksi. | U · [Koneksi][conn] · [Gambar koneksi][connpic] |
| D02 | P0 | New Queue — pilih kelompok private/public dan transactional. Properties — tinjau dan edit pengaturan yang tersedia. Nama dan urutan semua field **BELUM TERVERIFIKASI**. | [Queue][queues] · [MS properti][getq] |
| D03 | P0 | Permintaan tipe transaksi remote saat pertama mengirim pada referensi. VE memblokir move atomik yang tak bisa dibuktikan aman. | [Batas MSMQ][limits] · [Pindah][move] |
| D04 | P0 | New Message — teks, file sebagai body, encoding. Drag file membuka dialog. View/Edit — navigasi sebelumnya/berikutnya, preview, Save body. | [Pesan][messages] · [Viewer][viewer] |
| D05 | P0 | Konfirmasi hapus pesan didokumentasikan. VE mewajibkan konfirmasi juga untuk purge, hapus queue, move dan penggantian asli. Teks dan hitungan yang ditampilkan Cogin **BELUM TERVERIFIKASI**. | U · [Hapus][delete] |
| D06 | P1 | Edit/resend — Destination, Keep original message dan tindakan kirim. Perubahan bersifat draf sampai dikirim. | [Viewer][viewer] |
| D07 | P1 | Save/Load pesan, ekspor body ke direktori dengan pola nomor, label atau ID. Ekspor CSV memilih pemisah, kolom tampak/semua dan header. CSV berisiko mengubah data biner. | [Ekspor][export] · [Gambar body][bodypic] · [Gambar CSV][csvpic] |
| D08 | P1 | Add/Remove Columns dan editor kolom — sumber, tipe, sampel, ekspresi, nilai terpilih. Filter Editor — gabungkan beberapa kondisi. | [Kolom][columns] · [Filter][filter] |
| D09 | P1 | Import schema → bandingkan, ganti nama, pilih objek → Preview/Run → Run Changes. | [Schema][schema] |
| D10 | P1 | Select/Save/Manage Views — simpan kolom, sort, filter, limit dan interval. Duplikasi, ubah nama, hapus, gabung dengan AND/OR. | [Tampilan][views] |
| D11 | P1 | VE mengusulkan dialog izin dengan DACL awal, perubahan dan konfirmasi. Dialog setara dalam Cogin **BELUM TERVERIFIKASI**. | U · [Queue][queues] · [MS izin][setacl] |
| D12 | P2 | Bulk Paste — jumlah pengulangan, jeda milidetik, jumlah di clipboard dan total. Cancel menghentikan sisa pekerjaan. | [Bulk Paste][bulk] · [Gambar bulk][bulkpic] |
| D13 | P2 | Preferences — tema, ukuran teks, buka ulang koneksi, pemisah grup, deteksi viewer dan reset peringatan. Konfirmasi wajib VE selalu berlaku. | U · [Preferensi][prefs] |
| D14 | P2 | Kredensial alternatif dan QueueProxy terlihat di dialog vendor. Proxy khusus vendor di luar cakupan VE. | [MSMQ][direct] · [Gambar koneksi][connpic] |

Fitur tambahan referensi seperti viewer WCF/.NET XML, kolom Regex, kompresi, load balancing dan pengelolaan proyek dicatat sebagai kandidat P2. Penggunaan tipe .NET untuk membuka data tidak termasuk desain VE. [Viewer][viewer] · [Kolom][columns] · [Kompresi][compress] · [Penyaluran][balance] · [Grup][groups]

## Keputusan teknis yang perlu disetujui

### P0 · Move dan kirim ulang

| ID | Kondisi | Kebijakan VE yang diusulkan | Sumber |
|---|---|---|---|
| T01 | Dua queue fisik transactional lokal, identitas dan tipe keduanya terkonfirmasi | Gunakan satu transaksi MSMQ untuk seluruh seleksi. Receive berdasarkan lookup ID, periksa identitas, send salinan ke tujuan dalam transaksi yang sama, commit sekali. Abort jika satu saja gagal sebelum commit. Buktikan isi sumber dan tujuan setelah rollback. **BELUM TERVERIFIKASI** di Windows. | U · [MS begin][begin] · [MS lookup][lookup] · [MS send][send] |
| T02 | Induk ↔ subqueue atau antar-subqueue pada induk yang sama | Gunakan MQMoveMessage jika didukung, dengan transaksi bersama bila induk transactional. Jangan mengirim langsung ke subqueue. Perlu uji khusus sebelum diaktifkan. | [MS subqueue][sub] · [MS move][submove] |
| T03 | Sumber remote, tujuan remote, jenis campuran atau transactional belum diketahui | Blokir move yang memerlukan jaminan atomik. Transaksi receive via lookup memerlukan sumber lokal. Commit pengiriman jarak jauh tidak membuktikan penerimaan akhir. Copy tetap merupakan tindakan terpisah bila aman dan diizinkan. | U · [MS lookup][lookup] · [MS transaksi][tx] · [MS kirim/terima][txio] |
| T04 | Dua queue nontransactional | Usulan move lokal dengan copy, verifikasi salinan di tujuan lalu hapus identitas asli. Jika salinan tak terverifikasi, pertahankan sumber. Jika hapus gagal, laporkan potensi duplikat per pesan. Nonaktifkan jika identitas tidak bisa dibuktikan. | U · [Pindah][move] · [MS ID][id] |
| T05 | Commit mengembalikan error atau koneksi putus saat commit | Tampilkan **hasil belum pasti** dan hentikan retry otomatis. Cocokkan ID sumber, ID baru dan catatan operasi. Jika konsumen aktif membuat hasil tak dapat dipastikan, minta rekonsiliasi. Klaim “sumber tetap ada” hanya setelah rollback yang terbukti. | [MS transaksi][tx] |
| T06 | Copy, restore, edit/resend atau move fisik melalui send | Sebelum konfirmasi, jelaskan bahwa Message ID dibuat ulang, waktu kirim dan tiba ditetapkan sistem, lookup ID bersifat lokal, pengirim dan urutan bisa berubah. Tunjukkan label, korelasi, body dan extension yang dipertahankan atau diubah. | U · [MS ID][id] · [Sent][sent] · [Arrived][arrived] · [Lookup ID][lid] · [Batas][limits] |

**Contoh konfirmasi VE (P0, U, data ilustratif)**

> Pindahkan 12 pesan dari HOST-A / test_sumber ke HOST-A / test_tujuan? Seluruh pilihan diproses dalam satu transaksi. Pesan di tujuan mendapatkan ID baru serta waktu kirim dan tiba yang ditetapkan MSMQ. Pilih **Batal** atau **Pindahkan 12 pesan**.

Untuk setiap aksi destruktif, tampilkan komputer, nama lengkap queue, jumlah terdampak per queue, cakupan, waktu hitung, tujuan bila ada, dan konsekuensi. Default tombol adalah Batal. Bila hitungan gagal, blokir eksekusi. Bila pilihan, identitas queue, tujuan atau hitungan berubah, minta konfirmasi baru. Purge memengaruhi seluruh isi yang tersedia saat eksekusi. Pembacaan jumlah dan purge adalah dua panggilan berbeda, sehingga produsen aktif dapat mengubah cakupan di antaranya. [MS jumlah][count] · [MS purge][purge]

**Read-only (P0, U).** Terapkan di UI dan di batas perintah domain, termasuk shortcut, drop, tempel, impor, perubahan ACL dan pekerjaan tertunda. Buka handle dengan hak minimum. Periksa ulang mode dan izin kedua koneksi saat menjalankan pekerjaan. Tolak operasi yang mengubah queue atau pesan lewat koneksi terlindung. Tampilkan alasan dan sediakan pembatalan.

### P0 · Pembacaan, kapasitas dan operasi native

| ID | Keputusan VE | Dasar |
|---|---|---|
| A01 | `msmq-sys` memusatkan unsafe dan binding crate `windows` di `Win32::System::MessageQueuing`. RAII untuk queue, cursor, query, transaksi dan PROPVARIANT. Bedakan buffer milik Rust dari memori keluaran MSMQ. Lepaskan alokasi MSMQ sesuai kontrak tiap properti dengan MQFreeMemory. | U · [Binding Rust][win] · [Fungsi][api] · [Memori][free] · [Manajemen][mgmt] |
| A02 | `msmq-core` menyimpan trait yang dapat di-mock, validasi perintah, identitas seleksi, aturan read-only, status transaksi dan error bertipe dengan thiserror. Gunakan serde untuk data berversi, quick-xml untuk XML, tracing tanpa isi pesan maupun kredensial. Pemilihan evaluator XPath/JSONPath masuk P1. | U · F13–F19 |
| A03 | `app` menggunakan Rust stable, x86_64-pc-windows-msvc, eframe/egui native, egui_dock dan tabel virtual egui_extras. Tanpa webview dan tanpa bridge .NET. Worker khusus atau tokio menangani Win32 sinkron, parsing, disk dan transaksi. UI hanya mengirim permintaan dan memproses hasil yang siap. | U |
| A04 | Peek metadata memakai cursor mulai MQ_ACTION_PEEK_CURRENT lalu MQ_ACTION_PEEK_NEXT. Cache halaman dibatasi, ambil body sesuai kebutuhan melalui lookup ID. Gunakan kunci komputer, identitas queue, lookup ID dan ID pesan. Saat pesan hilang, tandai usang. Jangan mengganti target dengan baris berikutnya. | U · [Cursor][peek] · [Lookup ID][lid] · [Lookup][lookup] |
| A05 | Bila buffer terlalu kecil, baca ukuran, validasi batas lalu ulangi pada pesan yang sama. Jangan menganggap potongan byte lengkap. Beri batas pada ukuran preview, kedalaman XML/JSON dan alokasi data dari file. | U · [MS peek][peek] · [MS BinaryFormatter][bf] |
| A06 | Pakai MQMgmtGetInfo untuk PROPID_MGMT_QUEUE_MESSAGE_COUNT dan PROPID_MGMT_QUEUE_BYTES_IN_QUEUE. Queue tidak aktif bisa menghasilkan MQ_ERROR. Tampilkan “tidak tersedia”, hindari angka nol palsu. Pisahkan statistik journal dan ukuran body. | [Manajemen][mgmt] · [Jumlah][count] · [Byte][bytes] · [Properti][mgmtprops] |
| A07 | Batasi jumlah worker per host, gabungkan refresh yang bertumpuk, tandai permintaan dengan generasi koneksi dan abaikan hasil usang. Bedakan timeout UI dari hasil operasi aktual. Tampilkan kesalahan per komputer tanpa mengunci panel lain. | U · [Refresh][refresh] · [Remote][limits] |

## Rencana pembuktian dan rilis

Semua baris berikut adalah kriteria penerimaan dari U. Hasil aktual per fase tercatat setelah tabel. Skenario tanpa hasil masih **BELUM TERVERIFIKASI**.

| ID | Prioritas | Uji yang harus dijalankan | Bukti lulus yang diperlukan |
|---|---|---|---|
| V01 | P0 | Mock positif dan negatif di msmq-core untuk peek, send, delete, copy, move, read-only, pembatalan dan kegagalan tiap langkah transaksi. | Urutan panggilan, isi kedua queue, zero mutasi pada penolakan, abort saat gagal, hasil commit ambigu tanpa retry. |
| V02 | P0 | Windows dengan MSMQ aktif. Buat queue unik berawalan `test_` per run dan catat identitasnya. Tolak nama di luar prefix, queue lama atau identitas yang berubah. Cleanup hanya objek buatan run itu, termasuk setelah kegagalan. | Log pembuatan dan penghapusan berdasarkan daftar kepemilikan. Dilarang membersihkan semua queue berdasarkan prefix. |
| V03 | P0 | Akses ditolak, queue milik tes yang sudah dihapus, host uji remote mati, AD tersedia/tidak tersedia. | Error dibedakan dari antrean kosong, UI tetap merespons dan queue lain tetap bisa dipakai. Skenario tanpa prasyarat ditandai belum diuji. |
| V04 | P0 | Lebih dari 100.000 pesan, Unicode UTF-8/UTF-16, body besar, byte tidak valid, refresh saat consumer aktif. | Pada fixture stabil, bandingkan ID dan jumlah sebelum/sesudah peek, cek duplikasi atau kehilangan di batas halaman. Laporkan waktu halaman pertama dan puncak memori. Saat berubah, target usang ditolak. |
| V05 | P0 | Dua queue transactional lokal, multi-select, sukses, batalkan, tolak send, gagal di tengah, simulasi commit ambigu. | Verifikasi byte dan jumlah pada kedua sisi. Semua pesan sumber tetap ada pada abort, tanpa salinan parsial. Pastikan pemindahan tak didukung diblokir sebelum receive. |
| V06 | P0 | Semua jalur UI destruktif, konfirmasi, perubahan hitungan, read-only per koneksi, kirim ulang dan drop lintas koneksi. | Rekam tujuan, jumlah dan perubahan properti yang ditampilkan, uji pembatalan dan pastikan mock tidak menerima mutasi terlarang. |
| V07 | P1 | Round-trip arsip pesan dan definisi, file rusak, XPath namespace, JSONPath kosong, ACL ditolak, edit dengan/tanpa asli. | Bandingkan byte dan properti portabel, perbedaan schema, hak dan efek kesalahan. |
| V08 | P2 | Bulk send dengan jeda, overflow jumlah, cancel dan data menyerupai BinaryFormatter yang rusak. | Total terkirim benar, sisa dibatalkan, tampilan hanya-baca tanpa pemuatan assembly atau eksekusi payload. |
| V09 | P0 | GitHub Actions pada Windows, rustfmt, clippy dengan -D warnings, test workspace, uji MSMQ terisolasi, build release x64 MSVC, kemas installer, uji pasang dan jalankan di Windows bersih. | Log tiap langkah, versi toolchain, status fitur MSMQ dan pemeriksaan EXE. Bila runner tidak mendukung MSMQ, perlukan runner Windows yang mendukungnya sebelum meluluskan integrasi. |
| V10 | P0 | Rilis di repo VitoExplorer yang saat ini publik melalui tag versi setelah semua pemeriksaan wajib lulus. | Usulan satu aset unggahan `VitoExplorer-VE-Setup-x64.exe`, checksum pada catatan rilis. Arsip kode sumber otomatis GitHub terpisah dari aset unggahan. |

## Hasil verifikasi Windows

Pada 14 Desember 2026, GitHub Actions menjalankan [build main dari f8071bc](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49304318877) di Windows Server 2022. Total **29 tes lulus, 0 gagal**. Tes integrasi beratribut `ignore` dijalankan secara terpisah dengan `--ignored --test-threads=1 --nocapture`.

- **18 tes msmq-core** mencakup mock, pembatalan, perubahan jumlah, perpindahan transactional, penanganan kegagalan, arsip, pratinjau, XPath, JSONPath, kirim massal dan NRBF.
- **3 tes msmq-sys** memeriksa validasi nama, batas data dan kepemilikan buffer PROPVARIANT.
- **3 tes input egui** memeriksa shortcut dalam mode read-only, Ctrl+X setelah filter dan Escape saat menulis pesan.
- **5 tes integrasi MSMQ** memeriksa DACL, paging, Unicode, body 1 MiB, purge, queue yang sudah dihapus, transaksi serta kegagalan resolusi host. Log mencatat pembuatan dan penghapusan queue privat `test_ve_`. Pembacaan halaman pertama membutuhkan 2,17 ms dan peek 100.001 pesan membutuhkan 444,62 ms. Pengukuran ini dilakukan setelah pengisian, tanpa rendering UI, pada satu runner.
- **Distribusi** lulus fmt, Clippy dengan peringatan sebagai error, kompilasi release MSVC x64, pembuatan installer Inno Setup, instalasi senyap dan pembukaan frame pertama dari program terpasang melalui `--smoke-test`.

**Batas pengujian.** Sesi UI penuh dengan drag and drop, semua dialog perubahan data, jaringan AD, host remote nyata, refresh bersamaan dengan consumer dan penggunaan memori puncak **BELUM TERVERIFIKASI**. Mode smoke tidak membuka queue. Remote dan system queue hanya baca. Filter dan satu kolom kustom berlaku pada halaman aktif. Arsip definisi diterapkan ke queue yang sudah ada. Pengujian kirim massal menggunakan mock. Angka paging berasal dari tes cursor dan tidak mewakili laju kirim melalui UI.

### Rilis v0.1.0

[Run tag v0.1.0](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49305259431) pada commit `f8071bc` mengulangi 29 tes dengan 0 kegagalan. Lima tes integrasi selesai dalam 30,62 detik. Pembacaan halaman pertama memerlukan 2,42 ms dan seluruh 100.001 pesan 480,54 ms. Job verifikasi dan publikasi lulus.

[GitHub Release](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v0.1.0) memiliki satu aset unggahan [VitoExplorer-VE-Setup-x64.exe](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.1.0/VitoExplorer-VE-Setup-x64.exe) berukuran 5.466.777 byte. File unduhan publik cocok dengan SHA-256 dari job verifikasi dan catatan rilis.

```text
f5e4c9bfb8551f32215d35028202651ce3fa125db2352d0459ce2acab911a7ab
```

Pembungkus installer Inno Setup berupa PE32. Program yang dikemas berasal dari `target/x86_64-pc-windows-msvc/release/vito-explorer.exe`. Aktifkan MSMQ sebelum memasang. Installer belum ditandatangani dengan sertifikat penerbit.

## Rilis v0.2.0

[Unduh installer Windows x64](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.2.0/VitoExplorer-VE-Setup-x64.exe) · [GitHub Release](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v0.2.0)

Pada 14 Desember 2026, [main](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49318483565) dan [tag v0.2.0](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49318550177) menjalankan commit `b5aabd1`. Kedua run lulus. Setiap run menghasilkan **43 tes lulus, 0 gagal** pada Windows, terdiri dari 25 core, 3 sys, 9 antarmuka dan 6 integrasi dengan MSMQ aktif. Enam tes integrasi dijalankan terpisah dengan `--ignored`. Pada run tag, suite integrasi berlangsung 31,93 detik. Setelah queue diisi, cursor membaca halaman pertama dalam 2,45 ms dan 100.001 pesan dalam 444,11 ms. Waktu tersebut tidak mencakup rendering antarmuka.

Fmt, Clippy, build release MSVC x64, Inno Setup, pemasangan dan peluncuran frame pertama lulus. File EXE satu-satunya yang diunggah berukuran 5.666.760 byte. Unduhan publik cocok dengan hash dari runner tag dan catatan rilis. Pembungkus Inno Setup menggunakan PE32 dan memasang aplikasi Windows x64. File belum ditandatangani dengan sertifikat penerbit.

```text
4efbde85e11348184764d4dc55b56cd0660b28f1ed956dfa68f3328b7c70395a
```

### Catatan implementasi

Tahap data — 21 tes msmq-core dan Clippy lulus di Linux. Mencakup filter kolom dengan % dan angka, AND/OR, urut tanpa perubahan indeks sumber, validasi view dan CSV biner. Skema CSV VE menggunakan BodyHex dan ExtensionHex. Kompatibilitas dengan CSV Cogin **BELUM TERVERIFIKASI**.

Tahap antarmuka — 23 tes portabel, pemeriksaan format, Clippy MSVC dan actionlint lulus. Enam tes egui dengan worker simulasi lulus. Render uji memakai data sintetis tanpa akses queue. [Run antarmuka awal](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49316611511) pada 0983940 lulus dengan 36 tes Windows, termasuk statistik journal, instalasi dan uji peluncuran.

### Cakupan MSMQ 0.2.0

- L01–L06, M01–M02, M04–M08, C01–C05, K01–K05 dan K07–K09 diterapkan sebagian atau seluruhnya. Acuan visual utama [gambar MSMQ resmi][shot], [jendela][window], [toolbar View][viewpic], [shortcut][keys] dan [tab][tabs]. Lihat [render egui dengan data simulasi](https://github.com/rafaelvitoadrian/VitoExplorer/blob/main/docs/msmq-preview.png). Simulasi memakai worker pengganti dan rasterisasi perangkat lunak, tanpa koneksi Windows. Aplikasi terpasang tidak menyertakan data contoh.
- Tree komputer, Outgoing Queues (ringkasan), Public saat AD tersedia, Private, System dan Journals. Pilih grup untuk tabel queue. Buka queue dengan Ctrl+klik, klik tengah atau klik ganda dari tabel. Ctrl+T/W dan Ctrl+Tab mengelola tab pada komputer aktif. F5 memuat ulang, Alt+Enter membuka properti. Interval untuk daftar queue dan pesan diatur terpisah.
- Tabel virtual dengan 10, 100, 500, 1.000 atau 10.000 pesan per halaman. Klik judul untuk mengurutkan, klik kanan untuk pengelompokan, Ctrl+F untuk filter AND/OR. Kolom kustom hingga enam ekspresi XPath, JSONPath atau regex berawalan `re:`. Ctrl+Shift+S dan Ctrl+Shift+V menyimpan dan memilih tampilan. Pengaturan tampilan dan filter kolom disimpan lokal per komputer. Pencarian bebas hanya berlaku selama tab terbuka.
- Text, Hex, XML, JSON, UTF-16, Properties dan Extension. Deteksi NRBF hanya membaca header. GZip dan Deflate dibatasi 4 MiB setelah dekompresi, editor hanya UTF-8 sampai 64 KiB. Simpan/muat arsip VE, body mentah dan CSV VE. Operasi salin, pindah, impor dan arsip mempertahankan byte asli. Pengaturan kompresi berlaku untuk pratinjau, kolom kustom, pesan teks baru dan edit.
- Kirim ulang dari journal atau dead-letter lokal hanya ke tujuan lokal terpilih sesudah konfirmasi. Sumber dipertahankan. Bulk Paste memakai seleksi atau clipboard internal pada komputer yang sama. Maksimum 100.000 kiriman per batch, satu transaksi per pengiriman bila queue transactional.
- Batas kesetaraan — belum ada dukungan format privat .mq, WCF biner, pemuatan assembly .NET, subqueue move, penyeimbang beban, proyek dan folder kustom, seluruh preferensi, mutasi remote atau drag antarjendela. Sistem dan remote hanya baca. Penyortiran, filter dan grup berlaku pada halaman yang dimuat. Semua alur interaktif dan pengujian AD produksi **BELUM TERVERIFIKASI**. Lihat [batas MSMQ][limits], [pesan][messages], [tampilan][views], [format file][export], [kompresi][compress] dan [bulk][bulk].
- Pemeriksaan awal tahap akhir — 25 tes core, 2 tes sys portabel, 9 tes egui simulasi, fmt dan Clippy target MSVC lulus. Hasil pengujian ulang Windows tercantum di bagian rilis v0.2.0.

### Bukti per fitur minimum

Hasil berikut membatasi klaim pada perilaku yang diuji. Rujukan F01–F21 mengacu ke tabel fitur di atas.

- **F01–F04 · Koneksi dan statistik.** Tes Windows membuat dan menemukan queue privat, membaca jumlah, memeriksa properti journal dan membedakan host `.invalid` dari daftar kosong. Belum ada host AD, host remote aktif, maupun antrean outgoing berisi data untuk uji antarkomputer.
- **F05–F07 · Baca dan inspeksi.** Tes Windows melacak 100.001 ID unik, ukuran halaman 500 dan jumlah setelah peek. Tes lain memeriksa header Unicode, isi 1 MiB dan extension. Tes core mencakup dua urutan byte UTF-16, JSON, Hex, XML dengan DTD yang ditolak dan batas dekompresi. Memori puncak serta kinerja rendering dengan pengguna aktif belum diukur.
- **F08–F10 · Administrasi.** Tes Windows menjalankan create, set/get, send, purge, delete dan kegagalan membuka kembali queue privat yang dihapus. Dialog pembuatan dan edit diuji untuk pembatalan. Siklus lengkap melalui mouse untuk setiap jenis queue masih memerlukan validasi.
- **F11–F13 · Mutasi dan perlindungan.** Rollback dan commit native diuji pada sepasang queue transactional lokal. Mock memeriksa batch, pembatalan, akses ditolak, salinan tak terverifikasi, perubahan jumlah dan status commit ambigu. Simulasi mouse memeriksa permintaan konfirmasi copy/move dan penolakan drag read-only sebelum worker. Pemindahan lintas komputer dinonaktifkan.
- **F14–F16 · Editor dan file.** Mock memeriksa syarat mengganti pesan dan mempertahankan sumber saat replay. Tes core membaca kembali pesan biner, definisi dan CSV serta menolak kerusakan. Pemilih berkas Windows, distribusi schema multi-queue dan kompatibilitas .mq belum dibuktikan. Definisi VE diterapkan ke satu queue aktif yang tipe transaksinya sama.
- **F17–F19 · Tampilan dan izin.** Tes core mencakup filter, urut, XPath namespace, JSONPath, regex dan validasi view. Kolom kustom menghasilkan teks dari body UTF-8. DACL diuji di Windows dengan menolak hak peek dan mengembalikan izin awal. Editor DACL menggunakan SDDL dan belum menyediakan pemilih principal grafis.
- **F20–F21 · Beban dan NRBF.** Mock memeriksa batas kiriman, pembatalan, kegagalan parsial dan clipboard. Pengisian 100.001 pesan dalam uji paging tidak mengukur laju Bulk Paste. Tes NRBF memeriksa header dan memblokir editor setelah dekompresi GZip. Tidak ada pemuatan assembly atau eksekusi tipe .NET.

Tujuh skenario mouse tambahan dijalankan di luar suite CI, memakai input egui pada ukuran 1143 × 806 dengan pengganti worker yang mencatat permintaan. Tujuh lulus pada pengulangan terakhir. Skenarionya mencakup klik baris untuk peek, klik header untuk urut, Ctrl+klik untuk tab baru, kembali ke tab awal, drag dua baris untuk review move/copy, penolakan drag read-only dan pengosongan clipboard ketika read-only diaktifkan. Pemeriksaan awal toggle memakai koordinat yang meleset. Pengulangan memakai posisi aktual label di bilah status. Tidak ada pesan Windows yang diubah selama simulasi ini.

## Rilis v0.3.0

Windows CI pada tag adf5ae5 menghasilkan **49 tes lulus dan 0 gagal** pada 14 Desember 2026. Jumlahnya meliputi 29 tes core, 3 tes sys, 9 tes UI dan 8 tes pada layanan MSMQ nyata. Tes Active Directory dan antarmesin dikompilasi sebagai probe opsional dan belum dijalankan. Delapan tes integrasi dijalankan pada queue test_ve_ dan selesai dalam 28,94 detik. Peek 100.001 pesan memerlukan 411,89 ms setelah persiapan data, tanpa rendering. Fmt, Clippy, build MSVC, pengemasan EXE, instalasi dan peluncuran frame pertama lulus. [GitHub Actions](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49324165220)

Tujuh belas skenario egui yang dijalankan dalam simulasi lokal lulus. Simulasi memakai worker pengganti dan mencakup navigasi mouse serta render dialog baru. Pengujian awal dengan koordinat tree statis gagal setelah penambahan Custom Folders. Pengulangan memakai posisi aktual label queue.

Installer publik 5.711.872 byte cocok dengan SHA-256 dari runner dan catatan rilis. [Unduh EXE](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.3.0/VitoExplorer-VE-Setup-x64.exe) · [Rilis](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v0.3.0)

```text
e15d384bd45e63b9a7738197562eb7510022ef172d33daae1eabbb864e6d0688
```

### Cakupan 0.3.0

- **Search Queue** memakai peek lintas halaman dan menerapkan filter aktif. Scan dapat dibatalkan. Semua kecocokan dihitung dengan maksimum 10.000 baris yang bisa dibuka. Pengurutan di tabel utama tetap per halaman.
- **Subqueue** dapat dibuka berdasarkan nama. Native move dari queue utama memeriksa ID pesan dan memakai satu transaksi untuk batch transactional.
- **Remote** dimulai read-only. Dalam mode tulis, nyatakan tipe queue agar MSMQ memverifikasinya melalui API manajemen. Hapus pesan dan purge remote memerlukan queue nontransactional. Move lintas host nontransactional mempertahankan sumber bila salinan belum terverifikasi. Create, penghapusan queue, konfigurasi properti dan receive transaksional jarak jauh memerlukan queue lokal.
- **Schema Set** mengekspor definisi queue lokal. Impor menampilkan perubahan, queue baru, definisi sama, dan kesalahan. Hanya baris terpilih dijalankan. Perubahan lintas queue berjalan berurutan dan bisa selesai sebagian.
- **Folder, proyek, dan beban** meliputi folder dengan filter path, impor/ekspor daftar komputer, serta pembagian pesan terpilih secara bergilir ke queue lokal. Untuk queue transactional, seluruh pembagian memakai satu transaksi.
- **Migrasi CSV** menerima dua kolom Label dan Body dalam UTF-8. Skema biner VE tetap menerima body dan extension heksadesimal.
- **WCF** mendukung pratinjau read-only untuk subset MS-NBFX mandiri. Framing WCF, dictionary dan array belum didukung. Lihat [MS-NBFX](https://learn.microsoft.com/en-us/openspecs/windows_protocols/mc-nbfx/).
- **Cakupan tersisa** mencakup AD dan remote antarmesin nyata, impor langsung arsip .mq Cogin, drag keluar antarjendela, penemuan otomatis subqueue, perpindahan dari subqueue ke induk, dan verifikasi seluruh alur di desktop. Proyek VE menggunakan format sendiri.

## Rilis v0.4.0

Windows CI pada tag 634e551 menghasilkan **52 tes lulus dan 0 gagal** pada 15 Desember 2026. Jumlah mencakup 31 tes core, 3 sys, 10 aplikasi dan 8 tes layanan MSMQ. Fixture test_ve_ memverifikasi penemuan subqueue, pemindahan ke subqueue saudara dan pengembalian ke induk dengan Message ID asli. Probe AD dan antarmesin tetap opsional dan belum dijalankan. [Hasil CI](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49461625524)

Uji installer membuka dua jendela native. Tes aplikasi memeriksa penolakan drop di luar target, tujuan read-only, dan sumber nonaktif dengan koordinat simulasi. Drag dengan mouse fisik lintas DPI belum diuji secara manual.

Installer publik berukuran 5.732.187 byte. SHA-256 unduhan cocok dengan log runner dan catatan rilis. [Unduh EXE](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.4.0/VitoExplorer-VE-Setup-x64.exe)

```text
6ecf604a007ef9a46cd96947192176d358f7ce1df01a083929d4064e245dc277
```

### Cakupan 0.4.0

- Subqueue lokal terdaftar melalui MQMgmtGetInfo. Aksi **Return to Parent Queue** dan **Move to Subqueue** memakai MQMoveMessage, memeriksa Message ID dan jumlah sumber saat peninjauan, serta mempertahankan Message ID. Perpindahan pada queue transactional memakai satu transaksi.
- **New Window** membuka jendela native dalam satu proses. Seret ke queue tujuan atau tabel pesan pada jendela VE lain. Ctrl memilih copy. Aplikasi memeriksa jendela yang berada di bawah pointer, mode baca saja, dan identitas sumber sebelum membuka konfirmasi.
- WCF membaca dictionary statis MS-NBFS, dictionary sesi yang disertakan dalam capture, serta satu sized atau unsized envelope MS-NMF dengan encoding biner. Pratinjau membatasi input dan keluaran, serta melaporkan record yang belum didukung. Dictionary yang bergantung pada capture pesan sebelumnya, upgrade transport dan beberapa typed record masih di luar cakupan. Dictionary statis berasal dari .NET WCF dan didistribusikan dengan lisensi MIT. [Sumber dictionary](https://github.com/dotnet/wcf/blob/2c92580316c5152949f2d4fb2c50e13af56ae8b7/src/System.ServiceModel.Primitives/src/System/ServiceModel/ServiceModelStringsVersion1.cs)
- Format arsip .mq milik Cogin belum memiliki sampel atau spesifikasi yang tersedia di workspace. Impor CSV teks dan body mentah tetap tersedia. Probe Active Directory dan MSMQ antarmesin belum dijalankan tanpa lingkungan domain dan host uji terpisah.

## Rilis v0.4.1

Rilis ini menyertakan satu EXE Windows x64 yang bisa langsung dibuka. Uji Windows meluncurkan dua jendela aplikasi dari folder yang hanya berisi EXE tersebut. Semua 52 tes lulus, termasuk 8 tes MSMQ. Runner sudah memiliki mqrt.dll, sehingga kondisi DLL absen belum diuji saat peluncuran. Pemeriksaan file memastikan executable menunda pemuatan mqrt.dll dan tidak mengimpor Visual C++ Redistributable secara dinamis. [Hasil CI](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49839399132)

Ukuran EXE publik 13.410.304 byte. SHA-256 unduhan cocok dengan catatan rilis dan log runner. [Unduh VitoExplorer.exe](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.4.1/VitoExplorer.exe)

```text
191c79c21268081acab977dd9800290c8bc145e319b4d567551dfb63714d4470
```

## Checklist fase

- [x] Fase 0 — identifikasi statis unggahan, inventaris sumber publik, prioritas, batas verifikasi dan rancangan pengujian.
- [x] Persetujuan melanjutkan setelah Fase 0. Build EXE hanya melalui Windows runner GitHub.
- [x] Fase 1 — pembungkus msmq-sys untuk skenario yang dicakup enam uji integrasi Windows.
- [x] Fase 2 — msmq-core dan mock positif/negatif.
- [ ] Fase 3 — UI P0 dan pengujian integrasi MSMQ.
- [ ] Fase 4 — fitur P1 dan regresi.
- [ ] Fase 5 — fitur P2 dan regresi.
- [x] Fase 6 — CI/CD, installer, uji otomatis Windows dan rilis tag v0.1.0 sampai v0.4.0.

Setiap fase memerlukan hasil uji aktual, pembaruan checklist dan commit. Bukti dokumentasi bukan bukti kelulusan fitur. Hasil pemeriksaan Fase 0 pada Linux menggunakan Python, Pandoc (GFM), curl dan REA CLI 7.1.0 pada 14 Desember 2026

- Lulus — 96 ID unik pada 9 tabel, termasuk 21 baris fitur minimum. Jumlah sel sesuai header setiap tabel.
- Lulus — 180 tautan dari hasil render menuju 66 sumber unik. Seluruh 66 URL mengembalikan HTTP 200. Pemeriksaan HTTP hanya mengukur keterjangkauan.
- Lulus — SHA-256, ukuran unggahan, format dan ID bukti cocok dengan catatan inspeksi statis.
- Keterbatasan — tool MCP REA tidak muncul langsung di sesi ini. Pemeriksaan registrasi `rea doctor --client codex` melaporkan `config_drift` (exit 1). Inspeksi statis di atas berhasil melalui CLI.
- Belum dijalankan — QueueExplorer di Windows, uji Rust, MSMQ asli, GitHub Actions, pembuatan installer dan rilis. Belum ada kode produk pada fase ini.

### Fase 1 · catatan verifikasi

Dua uji portabel lulus di Linux. Clippy target x86_64-pc-windows-msvc dengan -D warnings lulus setelah perbaikan collapsible_if. Dua uji live ditulis untuk rollback/commit dan peek Unicode, body besar, purge, queue hilang. Eksekusi MSMQ asli masih menunggu Windows. Hanya tes berprefix test_ve_ yang memiliki fixture.

### Fase 2 · catatan verifikasi

Tujuh uji mock dan dua uji pembungkus lulus, 0 gagal. Clippy Windows MSVC lulus. Mock mencakup batch atomik, kegagalan send kedua, commit ambigu, pembatalan, perubahan jumlah, hak akses, seleksi dan copy tanpa verifikasi. Integrasi Windows masih menunggu runner.

### Fase 3 · catatan verifikasi

Clippy Windows MSVC lulus setelah perbaikan enum dan pembacaan UTF-16. Sembilan uji Linux lulus. UI dan dataset 100.000+ belum dijalankan. Implementasi awal membatasi remote serta system ke read-only dan perubahan ke queue aplikasi lokal. Statistik refresh 15 detik, tabel peek 500 baris per halaman. Batas preview 64 KiB body dan 16 KiB extension.

### Fase 4 · catatan verifikasi

Sebelas uji core dan dua uji sys lulus, termasuk round-trip arsip, penolakan file rusak, XPath namespace dan JSONPath. Clippy Windows MSVC lulus. Editor UTF-8 dan kolom kustom dibatasi 64 KiB per body. Filter dan satu kolom hasil bekerja per halaman. Definisi arsip diterapkan ke queue aktif dengan tipe transaksi sama. Izin memakai SDDL. Semua alur Windows belum dijalankan.

### Fase 5 · catatan verifikasi

Empat belas uji core dan dua uji sys lulus. Clippy MSVC lulus setelah tipe channel progress dikoreksi. Uji meliputi overflow, cancel, kegagalan parsial dan header NRBF. Deteksi bersifat heuristik dan editor dinonaktifkan untuk dugaan NRBF. Uji beban di Windows belum dijalankan.

### Fase 6 · catatan verifikasi

Rust stable 1.100.1 di Linux. cargo fmt --all --check lulus. cargo clippy --locked --workspace --all-targets --target x86_64-pc-windows-msvc -- -D warnings lulus. cargo test --locked --workspace menghasilkan 18 uji core dan 2 uji sys lulus dengan 0 gagal. actionlint 1.7.12 lulus. Saat pemeriksaan lokal awal, lima uji Windows masih BELUM TERVERIFIKASI, mencakup Unicode dan body besar, purge dan queue hilang, transaksi, akses ditolak, paging 100.001 pesan dan host tidak tersedia. Workflow Windows dirancang untuk menguji pemasangan dan peluncuran, lalu merilis satu installer VitoExplorer-VE-Setup-x64.exe lewat tag v0.1.0. Pada pemeriksaan lokal awal, build, pengujian UI dan rilis masih menunggu runner GitHub Windows. Remote dan system queue masih hanya-baca. Uji host tidak tersedia menggunakan domain .invalid. Pengujian pada jaringan AD nyata masih diperlukan.

### Validasi di GitHub Actions

Run `49302749369` pada `d00a4f5` gagal saat `live_acl_denies_peek` dengan `0xc0000374 STATUS_HEAP_CORRUPTION`. Format, Clippy dan unit test Windows lulus sebelum kegagalan tersebut. Perbaikan membungkus setiap PROPVARIANT dengan ManuallyDrop sejak konstruksi agar PropVariantClear tidak melepaskan buffer yang masih dimiliki Rust atau alokasi MSMQ. Ditambahkan uji regresi Windows serta log pembuatan dan penghapusan fixture. Setelah perbaikan, 20 uji lokal, fmt, Clippy MSVC dan actionlint lulus. Pengujian ulang Windows masih menunggu runner.

Pemeriksaan ulang REA 7.1.0 setelah registrasi diperbarui menghasilkan `healthy=true` untuk Codex dan skill. Sesi stdio menggunakan perintah dari konfigurasi Codex berhasil melakukan inisialisasi dan menemukan 285 alat termasuk `inspect_artifact`.

Run `49303652781` pada `9afb5ea` lulus pada langkah lima uji MSMQ dengan layanan Windows aktif. Cakupan mencakup penolakan peek oleh DACL, pembacaan 100.001 ID dalam halaman 500 tanpa konsumsi, label Unicode dan body 1 MiB, purge dan queue yang sudah dihapus, rollback dan commit transaksi lokal, serta kegagalan nama host .invalid. Uji tersebut membuktikan perilaku API pada fixture privat. UI interaktif, remote nyata dan AD masih **BELUM TERVERIFIKASI**.

Ketiga tes input egui yang ditambahkan pada `f8071bc` telah lulus di Windows. Bagian versi 0.2.0 mencatat hasil lanjutan.

<!-- refs -->

[ad]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms705032(v=vs.85)>
[api]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704996(v=vs.85)>
[arrived]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704047(v=vs.85)>
[backup]: <https://www.cogin.com/articles/how-to/msmq/backup-msmq-messages.php>
[balance]: <https://www.cogin.com/QueueExplorer/docs/msmq/load-balance.php>
[begin]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms703243(v=vs.85)>
[bf]: <https://learn.microsoft.com/en-us/dotnet/standard/serialization/binaryformatter-security-guide>
[bodypic]: <https://www.cogin.com/QueueExplorer/docs/_images/SaveMultipleBodies.png>
[browse]: <https://www.cogin.com/articles/how-to/msmq/browse-msmq-messages.php>
[bulk]: <https://www.cogin.com/QueueExplorer/docs/operations/mass-paste.php>
[bulkpic]: <https://www.cogin.com/QueueExplorer/docs/_images/BulkPasteSetup.png>
[bytes]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms706880(v=vs.85)>
[columns]: <https://www.cogin.com/QueueExplorer/docs/professional/user-defined-columns.php>
[compress]: <https://www.cogin.com/QueueExplorer/docs/operations/compressed-queues.php>
[conn]: <https://www.cogin.com/QueueExplorer/docs/introduction/general-connecting.php>
[connpic]: <https://www.cogin.com/QueueExplorer/docs/_images/MSMQ.png>
[count]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms703184(v=vs.85)>
[csvpic]: <https://www.cogin.com/QueueExplorer/docs/_images/Export.png>
[delete]: <https://www.cogin.com/articles/how-to/msmq/delete-message-from-msmq-queue.php>
[direct]: <https://www.cogin.com/QueueExplorer/docs/msmq/connect-to-msmq.php>
[dlq]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms706227(v=vs.85)>
[export]: <https://www.cogin.com/QueueExplorer/docs/operations/different-export-import-features.php>
[features]: <https://www.cogin.com/mq/qefeatures.php>
[filter]: <https://www.cogin.com/QueueExplorer/docs/operations/filtering.php>
[folders]: <https://www.cogin.com/QueueExplorer/docs/professional/custom-folders.php>
[free]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704238(v=vs.85)>
[getacl]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms703223(v=vs.85)>
[getq]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704346(v=vs.85)>
[grouping]: <https://www.cogin.com/QueueExplorer/docs/operations/grouping-of-similar-queues.php>
[groups]: <https://www.cogin.com/QueueExplorer/docs/operations/groups.php>
[history]: <https://www.cogin.com/mq/qehistory.php>
[id]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms705091(v=vs.85)>
[journal]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms702011(v=vs.85)>
[keys]: <https://www.cogin.com/QueueExplorer/docs/general-info/keyboard-shortcuts.php>
[lid]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms705751(v=vs.85)>
[limits]: <https://www.cogin.com/QueueExplorer/docs/msmq/limitations.php>
[lookup]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms702044(v=vs.85)>
[messages]: <https://www.cogin.com/QueueExplorer/docs/operations/messages.php>
[mgmt]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms700118(v=vs.85)>
[mgmtprops]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms701815(v=vs.85)>
[mmc]: <https://www.cogin.com/QueueExplorer/docs/msmq/differences-from-mmc.php>
[move]: <https://www.cogin.com/articles/how-to/msmq/move-msmq-message.php>
[msgprops]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms705262(v=vs.85)>
[peek]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms699825(v=vs.85)>
[prefs]: <https://www.cogin.com/QueueExplorer/docs/general-info/preferences.php>
[private]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms705278(v=vs.85)>
[purge]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms703188(v=vs.85)>
[queues]: <https://www.cogin.com/QueueExplorer/docs/operations/queues.php>
[refresh]: <https://www.cogin.com/QueueExplorer/docs/operations/auto-refreshing.php>
[ro]: <https://www.cogin.com/QueueExplorer/docs/general-info/read-only-mode.php>
[schema]: <https://www.cogin.com/QueueExplorer/docs/professional/schema-operations.php>
[send]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms711382(v=vs.85)>
[sent]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms702026(v=vs.85)>
[setacl]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms705190(v=vs.85)>
[setq]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms711412(v=vs.85)>
[shot]: <https://www.cogin.com/QueueExplorer/msmq/img/QueueExplorerProMain.png>
[sub]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms711414(v=vs.85)>
[submove]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms701502(v=vs.85)>
[tabs]: <https://www.cogin.com/QueueExplorer/docs/operations/tabs.php>
[tx]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms699870(v=vs.85)>
[txio]: <https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms702030(v=vs.85)>
[viewer]: <https://www.cogin.com/QueueExplorer/docs/operations/message-viewer.php>
[viewpic]: <https://www.cogin.com/QueueExplorer/docs/_images/ViewMenu.png>
[views]: <https://www.cogin.com/QueueExplorer/docs/professional/queue-views.php>
[win]: <https://microsoft.github.io/windows-docs-rs/doc/windows/Win32/System/MessageQueuing/index.html>
[window]: <https://www.cogin.com/QueueExplorer/docs/introduction/queueexplorer-window.php>

## v0.5.0 — private queues and Active Directory public queues

| Area | Behavior | Verification |
| --- | --- | --- |
| Local private/public queue properties | Journal storage quota in KB is readable and writable. Older VE archives omit this optional field and retain the destination quota. | Private quota round-trip added to the Windows live suite. Public domain validation pending. |
| Remote public queue | Creation uses the selected computer pathname. Directory resolution binds property, DACL and queue deletion operations to the public format name. Writes require a writable connection, a declared mode for existing queues, revalidation and native access rights. | Allow/deny planning covered by unit tests. Real domain lifecycle **BELUM TERVERIFIKASI**. |
| Nontransactional move | Looks for the new message ID on the destination and checks body, extension, label, priority, delivery, body type, application-specific value and correlation before removing the source. Scan budget is 60 seconds, checked between pages. | Failure can leave a duplicate. Cross-host move **BELUM TERVERIFIKASI**. |
| Columns and search | XPath, JSONPath and regex accept body, label or extension inputs. Missing payload and decompression failures are counted when searching. | Source selection tested. Search during concurrent consumption **BELUM TERVERIFIKASI**. |
| Saved views | Copy and rename from Manage Views. Renaming updates queue associations. | Windows UI interaction **BELUM TERVERIFIKASI**. |

Domain test on an isolated domain-integrated Windows machine with appropriate MSMQ rights. Set VE_MSMQ_TEST_PUBLIC_HOST to the target computer's MSMQ name and run `cargo test --locked -p msmq-sys --test deployment public_queue_lifecycle_on_domain_host -- --ignored --nocapture`. This creates uniquely named test_ve_ public queues in both transaction modes and cleans up by their returned format names. The standard GitHub-hosted runner exercises local private queues.

## v0.5.1 — akses langsung dan pengujian operasi pesan

- **Open Queue by Name** membuka tab setelah native peek handle berhasil dibuka. Nama disimpan selama koneksi aktif dan tetap ditampilkan bila enumerasi gagal. Public discovery memakai pathname DNS untuk host dengan FQDN.
- Editor mengenali BOM UTF-8, UTF-16 LE dan UTF-16 BE. Saat kirim ulang, byte order dan BOM dipertahankan. Pembuatan pesan UTF-16 menulis BOM. Editor dibatasi 64 KiB setelah dekompresi.
- Suite Windows menjalankan alur review dan execute melalui backend asli, termasuk penolakan konfirmasi kedaluwarsa, copy, move, purge dan pemeriksaan payload di kedua mode transaksi. Uji DIRECT=OS memakai komputer runner yang sama. Akses lintas mesin, perubahan ACL public dan kompatibilitas arsip Cogin tetap **BELUM TERVERIFIKASI**.

## v0.6.0 — operasi workgroup dan backup antrean

- Menangani private queue lokal saat MSMQ mengembalikan format DIRECT=OS. Host dan pathname harus cocok sebelum menulis. Tes integrasi pada v0.5.1 menemukan penolakan operasi send di workgroup.
- Menu Queue menyediakan Back Up All Messages dan Restore Message Backup. Format .vebackup menulis satu pesan per record. Restore memeriksa SHA-256 dan jumlah record sebelum mengirim. Windows mengunci file untuk pembacaan selama verifikasi dan restore. Backup memakai peek sehingga perubahan oleh produsen/konsumen selama pemindaian dapat memengaruhi isi.
- Outgoing Queue Status menampilkan status, jumlah dan ukuran antrean. Pause/resume membutuhkan koneksi writable dan pemeriksaan ulang sebelum menjalankan MQMgmtAction. Pengiriman antarhost dan pause/resume pada outgoing queue nyata **BELUM TERVERIFIKASI**.
- Load Balance mendukung tujuan remote untuk operasi nontransactional jika MSMQ dapat memverifikasi identitas queue. Pemindahan transactional tetap lokal. Preview WCF mendukung tambahan GUID, QName dan array numerik tertentu.

**Hasil Windows v0.6.0.** Pada commit 1159ba5, 58 tes lulus dan 0 gagal, termasuk 8 tes native serta 1 tes integrasi core yang memakai MSMQ asli. Cursor membaca 100.001 pesan dalam 593 ms pada fixture runner. Smoke test membuka EXE portabel. Tiga probe domain/remote dilewati karena lab tidak tersedia. Unduhan publik berukuran 13.522.432 byte, SHA-256 `97c2494084a4dda777e84bbab70eb665c7439fcff5169610fce5c9125400faa4`. [Log Windows](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/49975038667)

## v0.7.0 — operasi pada queue aktif

- [x] Mock memeriksa penolakan purge saat ID berubah walaupun jumlah tetap, termasuk pembatalan sebelum receive. Purge membaca ulang daftar lookup ID dan message ID saat konfirmasi, lalu menghapus hanya ID yang ditinjau. Pada queue transactional semua receive menggunakan satu transaksi. Nontransactional dapat berhenti setelah sebagian pesan dihapus.
- [x] Pengujian file mencakup kegagalan saat menulis, tujuan yang sudah ada, dan arsip terpotong. Backup membandingkan urutan ID pada dua pemindaian peek sebelum menerbitkan file. Ini mendeteksi perbedaan yang terlihat di kedua pemindaian. Produsen dan konsumen tetap berjalan selama prosesnya.
- [x] Pengujian Windows MSMQ atas pergantian pesan oleh thread lain, backup, restore dan purge pada kedua tipe queue. Penggantian terjadi di antara review dan eksekusi purge.

### Pencarian dan editor

- [x] Hasil pencarian seluruh queue memakai urutan, grup dan ukuran halaman aktif. Setiap halaman memindai ulang dari awal dengan peek dan menyimpan satu halaman hasil. Uji maju/mundur 10.017 baris meliputi nilai sama dan sort numerik. Perubahan di queue dapat menggeser hasil antarhalaman.
- [x] Uji round-trip UTF-8, UTF-8 BOM, UTF-16 LE/BE melewati batas preview. Editor membagi teks besar per bagian dengan batas 16 KiB saat dibuka dan mempertahankan encoding. Preview tetap 64 KiB. Batas payload 4 MiB juga mencakup extension saat kirim. Dialog edit mendukung priority, delivery, AppSpecific dan body type.

### Izin queue dan pemeriksaan rilis

- [x] Implementasi pemeriksaan nama akun Windows melalui LookupAccountNameW pada worker, penyusunan izin Allow per hak akses, perbandingan DACL dan konfirmasi dengan pemeriksaan ulang. Pengguna mengetik nama akun atau grup. Penelusuran seluruh direktori pengguna dan grup belum tersedia.
- [x] Pemeriksaan lokal menghasilkan 40 tes core dan 2 tes sys lulus. Clippy untuk target Windows MSVC dan actionlint lulus.
- [x] Verifikasi akun Windows lokal, penolakan nama akun yang tidak ditemukan dan penyusunan izin di runner. Akun domain remote **BELUM TERVERIFIKASI**.

Uji tambahan setelah tag v0.7.0 memakai Bulk Paste dari msmq-core untuk mengirim 10.000 salinan pada antrean uji privat. Uji menjalankan pencarian dengan 10.001 hasil, mengganti pesan pada thread lain, lalu memeriksa lagi halaman terakhir. Runner mengirim 10.000 salinan dalam 3,976 detik dan memeriksa ulang hasil setelah pergantian pesan pada queue.


[Run rilis Windows v0.7.0](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52027596876) pada 3820641 menghasilkan 65 tes lulus, 0 gagal, termasuk 10 tes MSMQ asli. Smoke test EXE portabel lulus. Unduhan publik 13.446.656 byte memiliki SHA-256 `94726c88506bd8db0af79d6332cd337f4a8df5b634ad184eeeac07a4e6b2a9da`. [Run setelah penambahan tes beban](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52027725961) pada b02d5a2 menghasilkan 66 tes lulus, 0 gagal. Tiga pengujian deployment untuk AD dan remote masih dilewati. Pengujian satu mesin belum mencakup operasi lintas host, beban berdurasi panjang, atau drag-and-drop fisik lintas DPI.

## v0.8.0 · Private dan public queue remote

Sumber kebutuhan P0 dan P1 berupa permintaan pengguna untuk mereplikasi operasi remote tanpa domain. Remote Queue Lab adalah sarana uji VE. Nama menu dan perilaku lab merupakan desain VE.

- [x] Delapan tes simulasi di `msmq-core/tests/remote_lab.rs` lulus lokal. Dua host, private dan public, move dua arah, kegagalan verifikasi, gangguan setelah konfirmasi, administrasi public, mode read-only, copy transactional dan rollback saat kuota terlampaui. Uji alamat langsung saat AD terputus juga memeriksa pencegahan move ke queue yang sama melalui alias.
- [x] P0 · Uji EXE dengan `--remote-lab` sebelum fitur MSMQ diaktifkan pada Windows runner.
- [x] P0 · Uji dua mode private queue dengan DIRECT=OS melalui nama komputer pada mesin Windows yang sama.
- [ ] P0/P1 · Dua komputer Windows terpisah, replikasi AD, ACL akun domain dan operasi public queue di domain asli **BELUM TERVERIFIKASI**.

- [x] P0 · Uji gabungan Windows melalui MappedPair. Nama public dan private logis dipetakan ke dua fixture private test_ yang dibuat sendiri. Transport, konfigurasi dan penyimpanan pesan menggunakan MSMQ asli di satu mesin.
- [x] P0 · Dua tes worker UI untuk alur pemeriksaan, konfirmasi, pengiriman dan fallback nama public saat direktori tidak tersedia.
- [ ] P0 · Reproduksi manual [langkah di README](../README.md#mencoba-dua-server-tanpa-active-directory) dan pilihan masuk lab melalui dialog ketika runtime tidak tersedia **BELUM TERVERIFIKASI**.

[Run awal Windows 02fdd05](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52066756935) lulus pada tahap pembukaan EXE lab dan suite MSMQ asli, termasuk kirim, peek, pemeriksaan mode dan kebijakan purge private melalui nama komputer sendiri. Pemeriksaan lokal lanjutan menghasilkan 50 tes lulus, termasuk 8 skenario lab. Clippy Linux dan target Windows MSVC, fmt dan actionlint lulus.

[Run tag v0.8.0](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52067288053) dan [run main](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52067287804) pada eb8e2f3 berhasil. Run tag menghasilkan **78 tes lulus dan 0 gagal**. Rinciannya 40 tes core, 8 skenario simulasi, 3 tes sys, 14 tes aplikasi dan 13 tes dengan MSMQ aktif (8 sys dan 5 core). Tiga tes deployment AD dan remote tetap dilewati. Uji melalui nama komputer sendiri mencakup copy dua arah. Uji gabungan menjalankan konfigurasi, send, copy, move dua arah, purge dan penolakan operasi transactional yang tidak didukung.

Kedua smoke test EXE lulus. Sebelum mengaktifkan MSMQ, runner membuka dua jendela lab dan memeriksa dua server read-only dengan empat queue berisi satu pesan per server. Runtime mqrt.dll sudah ada di runner. Pemeriksaan berkas unduhan mengonfirmasi delay-load mqrt.dll dan tidak menemukan impor dinamis Visual C++ Redistributable. [EXE publik x64](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.8.0/VitoExplorer.exe) berukuran 13.602.304 byte. SHA-256 `6660e1c0170d23e454184fe075c97287006d12381a9e47633b2ba7ed42113624` cocok dengan catatan rilis.

## v0.9.0 · Administrasi private dan transaksi antarhost

- [x] P0 · Simulasi pull transactional private ↔ public antardua server. Sepuluh tes lab lulus termasuk rollback seleksi saat ID kedua salah, kuota habis, tujuan offline, akses ditolak dan **Abort TX commit**. Total 52 tes lokal lulus. Clippy target Windows dan actionlint lulus.
- [x] P0 · Uji MSDTC pada runner Windows melalui nama komputer sendiri. [Run 05e7c6d](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52069372134) lulus. ID kedua yang salah membatalkan batch, lalu dua pesan berhasil dipindahkan bersama.
- [ ] P0 · Dua host Windows berbeda dan izin MSDTC jaringan **BELUM TERVERIFIKASI**.

Rancangan VE menggunakan receive dari sumber remote dan send lokal dalam satu transaksi eksternal pada mesin tujuan. Lihat [MS-MQOD §2.1.6](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-mqod/d073369f-1b47-4dbf-bee8-3563ced43140), [ketersediaan koordinator](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-mqod/2e8378e5-4564-439e-9fc6-2b7383fc1bd7), [MS-MQRR](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-mqrr/31b7854a-c9b0-4a2a-8fc5-a61a22bf22c3) dan [pengiriman ke outgoing queue](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms699870(v=vs.85)). Dukungan protokol bergantung pada versi Windows serta kebijakan RPC dan DTC. VE menolak transaksi yang tidak dapat dijalankan dan tidak mengulang commit dengan hasil tak pasti.

- [x] P0/P1 · Uji simulasi administrasi private queue pada host pemilik. Pembuatan dua tipe queue, perubahan label, journal, kuota dan DACL, penghapusan serta penolakan konfirmasi lama, host salah, akses ditolak dan perubahan jumlah pesan. Sebanyak 55 tes lokal lulus termasuk 3 tes private admin. Simulasi DACL hanya menyimpan teks.
- [x] P0/P1 · Proses EXE pemilik di Windows, uji pembuatan dan penghapusan queue private sementara.
- [ ] P0/P1 · Transport Windows OpenSSH pada dua host Windows terpisah **BELUM TERVERIFIKASI**.

VE menggunakan proses lokal pada host pemilik sesuai batas [MQGetQueueProperties](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704346(v=vs.85)), [MQSetQueueProperties](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms711412(v=vs.85)) dan [MQGetQueueSecurity](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms703223(v=vs.85)). Opsi Queue → Private Queue Administration adalah desain VE.

[Run awal administrasi private](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52069785005) gagal saat membaca identitas. [PROPID_Q_INSTANCE](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704939(v=vs.85)) berlaku hanya untuk public queue. Revisi memakai [nama format lokal](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms704126(v=vs.85)) dan [PROPID_Q_CREATE_TIME](https://learn.microsoft.com/en-us/previous-versions/windows/desktop/msmq/ms711428(v=vs.85)) dari komputer pemilik. Pada workgroup, nama format dapat dipakai ulang. Pembacaan menunggu detik pembuatan berakhir sebelum memberikan snapshot untuk konfirmasi. Perubahan jam sistem dan operasi serentak setelah pemeriksaan terakhir tetap merupakan batas metode ini.

### Hasil rilis v0.9.0

[GitHub Actions untuk tag](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52070508650) dan [main](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52070508180) pada f8ca7c5 berhasil. Run tag mencatat **87 tes lulus, 0 gagal**. Sebanyak 15 tes memakai layanan MSMQ aktif (8 sys dan 7 core), disertai 40 tes core, 3 tes administrasi private, 10 tes lab, 3 tes sys dan 16 tes aplikasi. Tiga probe deployment AD dan remote dilewati. Pemeriksaan fmt, clippy, pembukaan lab dan EXE standar lulus.

- [x] EXE sebagai proses pemilik melalui stdin/stdout pada satu runner. Membuat private queue transactional, membaca properti dan DACL, mengubah label Unicode, menolak snapshot lama, menghapus dan membuat ulang nama yang sama, menolak penghapusan berdasarkan identitas lama, lalu membersihkan fixture.
- [x] MSDTC melalui nama komputer sendiri. Setelah ID pesan kedua sengaja disalahkan, kedua ID sumber tetap ada dan tujuan kosong. Percobaan dengan ID valid memindahkan kedua pesan dan mempertahankan body serta extension.
- [x] Uji worker lab dari pembuatan queue private sampai pembatalan dan keberhasilan transaksi ke queue itu. Uji antarmuka memastikan review tersendiri dan penolakan saat kembali read-only.
- [ ] Pengujian fisik dua host, transport SSH Windows, DTC jaringan, perubahan DACL melalui SSH, serta interaksi mouse pada kedua dialog baru **BELUM TERVERIFIKASI**.

[EXE portabel](https://github.com/rafaelvitoadrian/VitoExplorer/releases/download/v0.9.0/VitoExplorer.exe) telah diunduh kembali. Satu aset GUI Windows x64 berukuran 13.744.128 byte dengan SHA-256 `1768580aaa4fbd21c031df0c91a81a61b2c53c6390488cb3c20c172d6166aa55` cocok dengan catatan rilis. Pemeriksaan impor menunjukkan xolehlp.dll dari Windows, mqrt.dll dimuat secara tertunda, dan tidak ada impor dinamis Visual C++ Redistributable.

## v1.0.0 · Rilis stabil
- [x] Uji beban opsional satu juta pesan, Bulk Paste 100.000 dan body mendekati 4 MiB pada runner Windows. Fixture private test_ dibuat dan dibersihkan oleh tes.
- [x] Suite awal 14 skenario terisolasi di msmq-core. Seluruh 56 tes lokal lulus. Simulasi 30 server memakai 15 pasang nama logis dan total 1.020 antrean di memori.
- [x] quick-xml diperbarui menjadi 0.41.0 untuk RUSTSEC-2026-0194 dan RUSTSEC-2026-0195. chrono diganti time. Audit RustSec mencatat dua dependensi transitif yang tidak dipelihara, paste dan ttf-parser.
- [x] Verifikasi otomatis Windows untuk monitor, dialog, sumber daya EXE dan alur pencadangan.

[Run beban Windows](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52277762666) pada 33d701a membuat satu juta pesan uji kosong di MSMQ asli, memeriksa setiap ID unik melalui peek 500 per halaman dalam 5,839 detik dan memeriksa jumlah tetap satu juta. Total waktu tes termasuk pembuatan dan pembersihan 389,57 detik. [Run reguler](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52277762534) lulus dengan 100.000 pengiriman dalam 20,51 detik dan body 4.177.920 byte, extension 3 byte, serta label Unicode. Ini pengukuran satu runner, bukan jaminan throughput jaringan.
- [x] Pemeriksaan lokal lanjutan menghasilkan 57 tes lulus dan 0 gagal. Clippy Linux dan Windows MSVC, fmt dan actionlint lulus.
- [x] Pengujian otomatis profil produksi, penyimpanan tema, pembatalan dialog dan pemulihan backup pada runner. Interaksi manual lintas DPI masih BELUM TERVERIFIKASI.
- [x] Tes lokal menjalankan 18 skenario terisolasi dalam satu tes agregat termasuk kegagalan DTC, hasil commit tidak diketahui, keterlambatan direktori, respons hilang dan versi pemilik tidak cocok. Lihat [panduan pengujian](RELEASE-1.0.md).
- [ ] AD, SSH dan MSDTC pada dua Windows fisik atau VM terpisah **BELUM TERVERIFIKASI**.

### Bukti final v1.0.0

[CI Windows commit b39fc00](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52279999402) lulus 93 tes tanpa kegagalan, terdiri atas 76 tes workspace dan 17 tes integrasi MSMQ asli yang dijalankan terpisah. EXE menjalankan 18 skenario sebelum aktivasi MSMQ dan lulus uji pembukaan aplikasi. Skenario ini juga tercakup dalam tes agregat workspace. Peek 100.001 pesan memerlukan 354 ms dan pengiriman 100.000 pesan memerlukan 19,06 detik. Uji sejuta pesan terpisah di atas memakai commit sebelumnya. Tiga pengujian lingkungan tambahan tidak dijalankan.

[Publikasi](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52280558045) mengambil artefak Windows dari run yang sudah lulus. [Rilis stabil](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v1.0.0) memiliki satu aset VitoExplorer.exe berukuran 14.198.272 byte. SHA-256 unduhan publik cocok dengan nilai GitHub `a0c5922c4bff8a923a3db29a793dff8e8f01c740f2d9e8309cb8d44f865a242d`. Pemeriksaan PE mengonfirmasi GUI x64, pemuatan tertunda mqrt.dll dan tidak ada impor dinamis Visual C++ Redistributable.

## v1.1.0 · Operasi antrean dan inspeksi

- [x] Pengujian lokal pemerataan berbasis jumlah, penolakan rencana kedaluwarsa dan read-only, pencarian duplikat, grup filter, folder dan batas pembacaan NRBF. Total 62 tes lokal termasuk 20 skenario dalam satu tes agregat.
- [x] Pencarian global dari **Search Queue** sudah memakai urutan lintas halaman sebelum rilis ini. Tabel utama tetap memfilter halaman aktif. V1.1 menambahkan menu header dan filter bertingkat.
- [ ] Uji perangkat fisik untuk drag antarjendela, perubahan DPI, pengaturan project, pintasan, navigasi tab dan dialog baru.
- [ ] AD, SSH dan MSDTC antarhost asli, kompatibilitas arsip Cogin, serta Authenticode belum terverifikasi. Tidak ada klaim kesetaraan penuh dengan QueueExplorer.

### Cakupan dan pekerjaan terbuka setelah pengujian

| Area | Batas versi 1.1.0 |
|---|---|
| Pemerataan | Berdasarkan snapshot jumlah antrean, maksimal 10.000 pemindahan per rencana. Satu host, 2–32 queue. Seluruh queue transactional harus lokal. Jalur tanpa transaksi berpotensi selesai sebagian. Perubahan eksternal setelah pemeriksaan terakhir tidak dapat dikunci oleh VE. |
| Antarmuka | Project mengingat urutan, grup server dan nama antrean untuk tab. Startup memakai snapshot pilihan pengguna, tanpa pemulihan otomatis seluruh posisi docking, tab filter sementara dan posisi layar setelah crash. Grup kosong tidak disimpan. Konfirmasi keselamatan tetap wajib. |
| Filter dan view | Grup OR berisi aturan AND, hingga 8 grup. Menu nilai memakai hingga 24 nilai berbeda halaman aktif. Join columns menggunakan kolom view kedua dan pengaturan view aktif. Belum ada penyunting pohon ekspresi bebas. |
| Pencarian | Laporan lintas queue terbatas pada ID, Correlation ID, label atau kecocokan body dan extension. Tidak merekonstruksi seluruh perjalanan pesan. Ringkasan server memakai data sampel terakhir. |
| Schema dan data | Pratinjau dan penyalinan definisi lokal tidak meliputi semua atribut MSMQ, ACL, atau migrasi penuh. Properti pesan yang bisa dikirim masih terbatas. NRBF menampilkan sebagian record secara statis. |
| Operasional | Uji berulang otomatis pendek tersedia. Uji 8–24 jam, pemantauan proses GUI jangka panjang, verifikasi pembaruan dalam aplikasi, backup dan replay terjadwal, serta notifikasi eksternal belum tuntas. Audit lokal bersifat best effort. |
| Lingkungan | Active Directory, SSH dan MSDTC pada dua host nyata, interoperabilitas .mq Cogin, pengujian manual visual dan tanda tangan penerbit tetap memerlukan validasi atau bahan tambahan. |

### Bukti final v1.1.0

- [x] [CI main](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52479512619) dan [CI tag](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/52479587718) pada 7e2cd17 masing-masing lulus 102 tes Windows. Sebanyak 83 tes workspace dan 19 tes integrasi MSMQ asli dijalankan pada runner Windows tunggal. Tiga tes tambahan untuk AD dan remote tidak dijalankan.
- [x] Pemerataan transactional 6/0/0 menjadi 2/2/2, pemeriksaan ulang rencana lama, verifikasi isi enam pesan dan pencarian salinan lintas dua queue tanpa mengonsumsi pesan.
- [x] Lab EXE 20 skenario, pengulangan terisolasi 10 detik dengan sampling memori, startup lab dan aplikasi, pemeriksaan versi EXE, fmt dan Clippy. Skenario juga diuji oleh satu tes agregat. Tidak dijumlahkan dua kali. RustSec lokal tanpa pembaruan basis data masih mencatat paste dan ttf-parser sebagai tidak dipelihara.
- [x] [Rilis v1.1.0](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v1.1.0) memiliki satu aset VitoExplorer.exe 14.607.872 byte. SHA-256 unduhan publik a0001ad62b1527741d80df0ecb8f606871a89daee5c54945bf13ef1abfce657c cocok dengan GitHub. GUI Windows x64, mqrt.dll dimuat tertunda, tanpa impor dinamis Visual C++ Redistributable.

## v1.1.1 · Rilis portable dan regresi laptop

- [x] [GitHub Actions v1.1.1](https://github.com/rafaelvitoadrian/VitoExplorer/actions/runs/53178751848) lulus. Repo Guard menerima satu laporan RustSec dengan nol temuan. Dependensi paste dan ttf-parser sudah dihapus.
- [x] Runner Windows x64 lulus 83 tes workspace dan 19 tes integrasi MSMQ satu mesin. Pemeriksaan versi EXE, startup, lab, fmt dan Clippy lulus.
- [x] [Rilis v1.1.1](https://github.com/rafaelvitoadrian/VitoExplorer/releases/tag/v1.1.1) memiliki satu aset VitoExplorer.exe (18.354.176 byte). SHA-256 unduhan publik cocok dengan catatan rilis dan API GitHub, `0386a8128535e68579a9af2e2e22b4023f06761b9dd8193a11bb137c081f3917`.
- [ ] Uji laptop A01–A05 untuk font, DPI, docking dan fokus keyboard, lalu B dan C sesuai akses. Lanjutkan D–H hanya dengan fixture uji berizin. Hasil AD, SSH dan MSDTC dua mesin nyata masih menunggu lingkungan yang sesuai.

[Checklist pengujian laptop](TEST-1.1.md) · [Prompt ChatGPT Desktop](PROMPT-1.1.md)
