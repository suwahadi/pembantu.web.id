# PRD — Rewrite Pembantu.web.id ke Rust

| Item | Nilai |
|---|---|
| Status | Draft untuk review |
| Tanggal | 29 November 2026 |
| Pemilik | suwahadi |
| Toolchain | Rust stable 1.100.1, edition 2024 |
| Acuan perilaku | Kode Laravel 12 + Livewire di commit `d7d166e` (tidak lagi ada di branch aktif) |

---

## 1. Latar Belakang

Pembantu.web.id adalah marketplace jasa tenaga kerja rumah tangga (ART/PRT, Babysitter, Perawat Lansia, Tukang Kebun, Sopir). Visitor memesan worker milik agency, membayar lewat Midtrans, lalu dana ditahan sebagai escrow sampai pekerjaan selesai. Setelah itu dana dicairkan ke agency, atau dikembalikan ke visitor jika ada sengketa. Refund dan payout dilakukan manual oleh admin lewat transfer bank.

Versi sekarang dibangun dengan Laravel 12, Livewire 3, dan PostgreSQL di Replit. Audit kode menemukan sejumlah masalah pada alur uang dan status:

| # | Masalah di versi Laravel | Dampak |
|---|---|---|
| B1 | Resolusi dispute parsial memanggil method ledger yang tidak ada | Dispute parsial selalu gagal |
| B2 | Fee platform 5% dicatat di order, tetapi release dan payout memakai total penuh | Platform tidak pernah menerima fee |
| B3 | Webhook Midtrans tidak mencocokkan nominal, tidak menulis ledger saat settlement, dan selalu membalas 200 meski gagal | Pembayaran bisa salah nominal, ledger tidak lengkap, Midtrans tidak mengirim ulang |
| B4 | Jadwal auto-release ada di Console Kernel yang tidak dimuat, tidak ada proses scheduler di deploy, dan patokan waktunya `updated_at` | Escrow tidak pernah dilepas otomatis |
| B5 | Pengecekan role memakai kolom berbeda (`name` vs `code` yang tidak ada) | Otorisasi rapuh |
| B6 | Banyak perubahan status yang tidak melewati state guard, termasuk nilai status payout yang tidak valid | Status bisa tidak konsisten |
| B7 | Visitor bisa membayar sebelum agency menandatangani kontrak | Agency terikat order yang belum disetujui |
| B8 | Katalog publik hanya menampilkan worker dan agency berstatus `verified`, tetapi tidak ada UI untuk memverifikasi | Worker baru tidak pernah tampil |
| B9 | Pembulatan fee dengan dua kali cast float ke int | Selisih 1 rupiah antara subtotal + fee dan total |
| B10 | ID numerik dipakai di URL pesanan dan pembayaran | Rentan enumerasi |

## 2. Tujuan

1. Menulis ulang aplikasi ke Rust dengan cakupan fitur setara versi Laravel.
2. Memperbaiki seluruh masalah B1–B10.
3. Menjamin kebenaran alur uang: setiap rupiah tercatat di ledger double-entry, idempoten, dan aman dari race condition.
4. Deploy sebagai satu binary di Docker pada VPS, dengan scheduler dan job worker di dalam binary.
5. Memigrasikan seluruh data dari database PostgreSQL versi Laravel tanpa kehilangan data, dan pengguna tetap bisa login dengan password lama.

## 3. Di Luar Cakupan

- Fitur baru di luar paritas: review dan rating oleh visitor, chat, aplikasi mobile, notifikasi SMS, disbursement otomatis, refund melalui API Midtrans, validasi rekening otomatis via API bank, multi-bahasa, multi-mata uang.
- Halaman admin yang di versi Laravel masih berupa kerangka kosong: tambah order manual, tambah worker oleh admin, tambah agency oleh admin, dan tambah order oleh agency.
- Perubahan desain visual besar. Tampilan mengikuti versi sekarang dengan Tailwind.

## 4. Persona dan Role

| Role | Deskripsi | Cara mendapat role |
|---|---|---|
| Visitor | Pencari jasa: memesan, membayar, mengonfirmasi, membuka dispute | Registrasi dengan pilihan "Visitor" |
| Agency | Penyalur tenaga kerja: mengelola worker, menandatangani kontrak, menjalankan order, menerima payout | Registrasi dengan pilihan "Agency", otomatis dibuatkan profil agency |
| Admin | Operator platform: verifikasi, dispute, refund, payout, monitoring | Diberikan oleh admin lain atau seeder |

Satu user bisa memiliki lebih dari satu role. Akses halaman ditentukan oleh role.

## 5. Kebutuhan Fungsional

Setiap user story memiliki kriteria penerimaan (KP).

### 5.1. Publik

**F-PUB-1 Beranda.** Menampilkan kategori jasa, worker unggulan, dan pencarian cepat.
- KP: hanya worker aktif, tersedia, terverifikasi, dan milik agency terverifikasi yang tampil.

**F-PUB-2 Pencarian worker** di `/cari`.
- Filter: kategori, lokasi, rating minimal, kata kunci (nama atau bio).
- Urutan: rating, jumlah ulasan, pengalaman, terbaru, harga termurah, harga termahal.
- Paginasi 12 item per halaman. Filter tersimpan di query string sehingga bisa dibagikan.
- Interaksi filter memakai HTMX tanpa reload halaman penuh.
- KP: `/search` dialihkan permanen (301) ke `/cari`.

**F-PUB-3 Profil worker** di `/worker/{public_id}`.
- Menampilkan foto, kategori, bio, pengalaman, skill, skema harga, area layanan beserta biaya tambahan, nama agency, dan tombol "Pesan".
- KP: `public_id` berupa 8 karakter acak. Worker yang tidak memenuhi syarat F-PUB-1 menghasilkan 404.

### 5.2. Autentikasi dan Profil

**F-AUTH-1 Registrasi.** Nama (3–50), email unik, telepon unik (10–15 digit), password minimal 8 karakter dengan konfirmasi, dan role (visitor/agency).
- KP: registrasi sebagai agency membuat baris `agencies` berstatus `unverified`.

**F-AUTH-2 Login dan logout.** Login dengan email dan password.
- KP: hash bcrypt dari Laravel diterima, lalu di-rehash ke Argon2id saat login berhasil.
- KP: login dibatasi 5 percobaan per menit per kombinasi IP dan email.
- KP: session ID diganti setelah login. Logout menghapus session.

**F-AUTH-3 Profil.** User mengubah nama, telepon, alamat, dan password (dengan password lama). Tersedia untuk ketiga role.

**F-AUTH-4 Onboarding.** Setelah registrasi pertama, user diarahkan ke halaman onboarding singkat sesuai role.

### 5.3. Rekening Bank

**F-BANK-1** Visitor dan agency menambah rekening: kode bank, nama bank, nomor rekening (8–30 digit angka), dan nama pemilik (3–120 karakter).
- KP: rekening baru berstatus `unverified`.

**F-BANK-2** Pemilik menetapkan satu rekening sebagai utama. Rekening utama wajib berstatus `verified`.

**F-BANK-3** Pemilik menghapus rekening yang tidak sedang dipakai oleh refund atau payout yang belum dibayar.

**F-BANK-4** Admin memverifikasi atau menolak rekening, dengan catatan admin.

### 5.4. Agency

**F-AG-1 Dashboard:** jumlah worker, order aktif, kontrak menunggu tanda tangan, saldo payable, dan payout terakhir.

**F-AG-2 Kelola worker.**
- Daftar worker dengan pencarian dan status aktif.
- Tambah dan ubah worker: nama, jenis kelamin, tanggal lahir, foto (JPG/PNG/WebP maksimal 2 MB), kategori, lokasi, bio, pengalaman, ketersediaan, dan status aktif.
- Skill sebagai tag dari master `service_skills` sesuai kategori, dengan penanda skill utama.
- Skema harga lebih dari satu: per jam, harian, mingguan, bulanan. Masing-masing memiliki harga, durasi min/maks, minimal order, dan penanda default.
- Area layanan lebih dari satu: lokasi, radius, biaya tambahan, dan penanda area utama.
- KP: worker baru berstatus `unverified` sampai diverifikasi admin. Perubahan nama, foto, kategori, atau dokumen mengembalikan worker ke `unverified` dan menyembunyikannya dari katalog. Perubahan harga, area, skill, dan ketersediaan tidak memengaruhi status verifikasi.
- KP: agency hanya bisa melihat dan mengubah worker miliknya.

**F-AG-3 Antrean kontrak.** Daftar kontrak berstatus `signed_by_visitor`. Agency bisa menandatangani atau menolak dengan alasan.
- KP: kontrak yang ditandatangani agency membuat order `pending_payment` dan mengirim notifikasi ke visitor.
- KP: kontrak yang tidak ditanggapi dalam `CONTRACT_AGENCY_SIGN_HOURS` (default 48 jam) otomatis menjadi `expired`.

**F-AG-4 Order.** Daftar order dengan filter status, dan detail order dengan timeline.
- Aksi "Mulai Pekerjaan" (`paid_escrow → in_progress`) dan "Tandai Selesai" (`in_progress → completed_by_agency`).

**F-AG-5 Wallet ledger.** Riwayat mutasi akun `agency:{id}:payable` beserta saldo berjalan.

**F-AG-6 Rekening bank.** Sesuai F-BANK.

### 5.5. Visitor

**F-VIS-1 Checkout wizard** di `/checkout/{public_id}`.
1. Skema (per jam, harian, mingguan, bulanan) dan tanggal mulai serta selesai.
2. Lokasi kerja, alamat lengkap (10–1000 karakter), dan lingkup pekerjaan (10–2000 karakter).
3. Ringkasan harga dan pratinjau kontrak, lalu tanda tangan visitor.
- KP: tamu diarahkan ke login lalu kembali ke checkout.
- KP: pemilik agency tidak bisa memesan worker agencynya sendiri.
- KP: harga dihitung di server menurut aturan di bagian 6.4, bukan dari input browser.
- KP: setelah ditandatangani, visitor melihat status "Menunggu persetujuan agency".

**F-VIS-2 Pembayaran** di `/pembayaran/{order_code}`.
- Metode: Virtual Account BCA, BNI, Mandiri, BRI, Permata, dan GoPay.
- Menampilkan nomor VA atau QR/deeplink GoPay, nominal, dan batas waktu, dengan tombol "Perbarui status".
- KP: hanya bisa dibuka oleh pemilik order dengan status `pending_payment`.
- KP: membuka ulang halaman menampilkan instruksi pembayaran yang masih berlaku, bukan membuat charge baru.
- KP: visitor bisa mengganti metode selama order masih `pending_payment`. Charge lama dibatalkan via API Midtrans sebelum charge baru dibuat.

**F-VIS-3 Daftar pesanan** di `/pesanan`: kontrak yang menunggu agency, order aktif, dan riwayat.

**F-VIS-4 Detail pesanan** di `/pesanan/{order_code}`: status, kontrak, pembayaran, timeline, dan aksi sesuai status.
- Aksi "Konfirmasi Selesai" (`completed_by_agency → completed`).
- Aksi "Batalkan Pesanan" selama status `pending_payment`, dengan konfirmasi. Charge Midtrans yang aktif dibatalkan via API sebelum order menjadi `cancelled`.
- Aksi "Ajukan Dispute" sesuai F-VIS-5.

**F-VIS-5 Dispute** di `/pesanan/{order_code}/dispute`. Keluhan (20–2000 karakter) dan bukti opsional (gambar atau PDF, maksimal 5 file @ 5 MB).
- KP: dispute bisa dibuka pada status `paid_escrow`, `in_progress`, `completed_by_agency`, atau `completed` selama masih dalam dispute window.
- KP: satu order hanya boleh memiliki satu dispute aktif.

**F-VIS-6 Wallet ledger.** Riwayat mutasi akun `customer:{id}:refundable`.

**F-VIS-7 Rekening bank.** Sesuai F-BANK. Rekening terverifikasi diperlukan sebelum refund bisa dibayarkan.

### 5.6. Admin

**F-ADM-1 Dashboard:** total order per status, GMV, pendapatan platform, escrow tertahan, dispute terbuka, refund dan payout yang menunggu, serta peringatan rekonsiliasi.

**F-ADM-2 User.** Daftar dengan filter role, status, dan pencarian. Admin bisa membuat dan mengubah user, mengatur role, serta menonaktifkan user. Halaman agency adalah daftar user dengan filter role agency.

**F-ADM-3 Verifikasi agency dan worker.** Daftar agency dan worker dengan filter status verifikasi. Admin bisa memverifikasi atau menolak dengan alasan (perbaikan B8).

**F-ADM-4 Order.** Daftar dengan statistik, pencarian, dan filter status. Detail order menampilkan kontrak, pembayaran, escrow, dispute, refund, payout, ledger, dan timeline.

**F-ADM-5 Pembayaran.** Daftar dan detail payment beserta semua attempt dan payload callback. Tersedia tombol "Cek status ke Midtrans".

**F-ADM-6 Escrow.** Daftar escrow hold dengan filter status dan total nominal tertahan.

**F-ADM-7 Dispute.** Antrean dan detail dispute beserta bukti. Admin bisa mengubah status ke `investigating`, lalu memutuskan:
- Refund penuh
- Release penuh
- Parsial (nominal refund ditentukan admin, sisanya di-release)
- Tolak (order kembali ke status sebelum dispute)
- KP: setiap keputusan memerlukan konfirmasi dan catatan resolusi.

**F-ADM-8 Antrean refund.** Status `queued → processing → paid`, atau `cancelled`.
- Saat menandai paid: upload bukti transfer (gambar atau PDF), nomor referensi transfer, dan catatan.
- KP: snapshot rekening (nama bank, nomor, nama pemilik) disimpan saat refund dibuat.

**F-ADM-9 Antrean payout.** Status `queued → processing → paid`, atau `failed` lalu `queued` kembali. Saat menandai paid berlaku hal yang sama dengan F-ADM-8.

**F-ADM-10 Rekening bank.** Sesuai F-BANK-4.

**F-ADM-11 Wallet ledger global.** Filter akun, tipe referensi, dan rentang tanggal, serta neraca semua akun.

**F-ADM-12 Audit log.** Daftar audit log dengan filter aksi, model, dan aktor.

### 5.7. Notifikasi

Notifikasi disimpan di database dan ditampilkan sebagai ikon lonceng di navbar beserta jumlah yang belum dibaca. Pemicunya:

- Kontrak ditandatangani, ditolak, atau kedaluwarsa
- Pembayaran berhasil atau gagal
- Pekerjaan dimulai atau diselesaikan agency
- Visitor mengonfirmasi selesai
- Dispute dibuka atau diputuskan
- Refund atau payout dibayarkan

## 6. Aturan Bisnis

### 6.1. State machine kontrak

| Dari | Ke | Pemicu |
|---|---|---|
| `draft` | `signed_by_visitor` | Visitor menandatangani di checkout. Isian wizard disimpan di form sampai langkah terakhir, sehingga kontrak langsung tercatat berstatus `signed_by_visitor` saat ditandatangani |
| `signed_by_visitor` | `active` | Agency menandatangani, order `pending_payment` dibuat |
| `signed_by_visitor` | `rejected` | Agency menolak |
| `signed_by_visitor` | `expired` | Melewati `CONTRACT_AGENCY_SIGN_HOURS` |
| `draft` | `expired` | Draft tidak ditandatangani dalam 24 jam |

### 6.2. State machine order

| Dari | Ke | Pemicu |
|---|---|---|
| `pending_payment` | `paid_escrow` | Webhook settlement dengan nominal cocok |
| `pending_payment` | `cancelled` | Pembayaran expire, cancel, atau deny pada attempt terakhir, atau visitor membatalkan |
| `paid_escrow` | `in_progress` | Agency mulai pekerjaan |
| `paid_escrow` | `disputed` | Visitor membuka dispute |
| `in_progress` | `completed_by_agency` | Agency menandai selesai |
| `in_progress` | `disputed` | Visitor membuka dispute |
| `completed_by_agency` | `completed` | Visitor mengonfirmasi, atau otomatis setelah `AUTO_CONFIRM_HOURS` |
| `completed_by_agency` | `disputed` | Visitor membuka dispute |
| `completed` | `payout_pending` | Auto-release setelah `DISPUTE_WINDOW_HOURS` sejak `completed_at` |
| `completed` | `disputed` | Visitor membuka dispute dalam window |
| `disputed` | `refund_pending` | Keputusan refund penuh, atau parsial dengan refund > 0 |
| `disputed` | `payout_pending` | Keputusan release penuh |
| `disputed` | status sebelum dispute | Dispute ditolak |
| `refund_pending` | `refunded` | Refund penuh dibayar |
| `refund_pending` | `payout_pending` | Keputusan parsial: refund dibayar, payout belum |
| `refund_pending` | `partially_refunded` | Keputusan parsial: refund dan payout sudah dibayar |
| `payout_pending` | `released` | Payout dibayar (keputusan release penuh atau auto-release) |
| `payout_pending` | `partially_refunded` | Keputusan parsial: payout dibayar, refund sudah lebih dulu dibayar |

Status terminal: `refunded`, `partially_refunded`, `released`, `cancelled`.

Untuk keputusan parsial, jika payout dibayar lebih dulu, status tetap `refund_pending` sampai refund dibayar, lalu menjadi `partially_refunded`.

Saat dispute ditolak dan order kembali ke `completed`, dispute window dihitung ulang dari waktu penolakan.

### 6.3. State machine lainnya

| Entitas | Status | Transisi |
|---|---|---|
| Payment attempt | `initiated`, `pending`, `settlement`, `expire`, `cancel`, `deny`, `refund`, `chargeback`, `amount_mismatch` | `initiated → pending → settlement/expire/cancel/deny`. `settlement → refund/chargeback` hanya dicatat dan memicu peringatan admin |
| Escrow | `hold`, `released`, `refunded`, `split` | `hold → released`, `hold → refunded`, `hold → split` (keputusan parsial). Semua selain `hold` bersifat terminal |
| Dispute | `open`, `investigating`, `resolved`, `rejected` | `open → investigating → resolved/rejected`, `open → resolved/rejected` |
| Refund | `queued`, `processing`, `paid`, `cancelled` | `queued → processing → paid`, `queued/processing → cancelled` |
| Payout | `queued`, `processing`, `paid`, `failed` | `queued → processing → paid`, `processing → failed → queued` |
| Verifikasi (agency, worker, rekening) | `unverified`, `verified`, `rejected` | `unverified → verified/rejected`, `rejected → unverified` setelah data diperbaiki |

Setiap status di Rust adalah `enum`. Setiap entitas memiliki satu fungsi transisi yang mengembalikan error untuk transisi yang tidak terdaftar di tabel ini.

### 6.4. Perhitungan harga

1. Ambil skema harga worker yang aktif sesuai skema yang dipilih, prioritaskan yang bertanda default. Jika tidak ada, checkout ditolak dengan pesan yang jelas (versi Laravel diam-diam memakai skema lain).
2. Hitung `days = (end_date - start_date) + 1`, lalu jumlah unit:
   - Per jam: `days × 8`
   - Harian: `days`
   - Mingguan: `ceil(days / 7)`
   - Bulanan: jumlah bulan kalender yang tersentuh, minimal 1
3. `subtotal_layanan = max(unit × harga, minimal_order)`
4. `biaya_area = additional_fee_idr` dari area layanan yang cocok dengan lokasi kerja, jika ada.
5. `total = subtotal_layanan + biaya_area`
6. `platform_fee = total × PLATFORM_FEE_BPS / 10000`, dibulatkan ke bawah (default 500 bps atau 5%). `agency_amount = total - platform_fee` (perbaikan B9).
7. Fee sudah termasuk dalam harga yang dibayar visitor.

Semua perhitungan memakai `MoneyIdr` dengan aritmetika bilangan bulat yang diperiksa terhadap overflow.

### 6.5. Ledger double-entry

Setiap entri memindahkan `amount` dari `debit_account` ke `credit_account`. Saldo sebuah akun dihitung sebagai `total kredit - total debit`.

| Akun | Arti |
|---|---|
| `external:gateway` | Sumber dana masuk dari gateway |
| `escrow:hold` | Dana visitor yang ditahan platform |
| `platform:revenue` | Pendapatan fee platform |
| `agency:{id}:payable` | Kewajiban platform kepada agency |
| `customer:{id}:refundable` | Kewajiban platform kepada visitor |
| `external:bank_out` | Dana keluar lewat transfer manual |

| Kejadian | Entri | `entry_key` |
|---|---|---|
| Settlement | `external:gateway → escrow:hold` sebesar total | `ORDER:{id}:SETTLEMENT` |
| Release penuh | `escrow:hold → agency:{a}:payable` sebesar agency_amount, dan `escrow:hold → platform:revenue` sebesar platform_fee | `ORDER:{id}:RELEASE:AGENCY`, `ORDER:{id}:RELEASE:FEE` |
| Refund penuh | `escrow:hold → customer:{c}:refundable` sebesar total | `ORDER:{id}:REFUND` |
| Parsial (refund R, release S = total − R) | `escrow:hold → customer:{c}:refundable` sebesar R, `escrow:hold → platform:revenue` sebesar `fee_s = S × PLATFORM_FEE_BPS / 10000` dibulatkan ke bawah, dan `escrow:hold → agency:{a}:payable` sebesar `S - fee_s` | `ORDER:{id}:SPLIT:REFUND`, `ORDER:{id}:SPLIT:FEE`, `ORDER:{id}:SPLIT:AGENCY` |
| Refund dibayar | `customer:{c}:refundable → external:bank_out` | `REFUND:{id}:PAID` |
| Payout dibayar | `agency:{a}:payable → external:bank_out` | `PAYOUT:{id}:PAID` |

Aturan:
- Entri ditulis dengan `INSERT ... ON CONFLICT (entry_key) DO NOTHING`, di transaksi yang sama dengan perubahan status.
- Entri bernominal 0 tidak ditulis.
- Ledger hanya boleh ditambah. Koreksi dilakukan dengan entri pembalik.

Invarian yang diuji otomatis dan diperiksa harian oleh job rekonsiliasi:
- Jumlah saldo semua akun = 0.
- Saldo `escrow:hold` = jumlah `amount_idr` escrow berstatus `hold`.
- Saldo `agency:{a}:payable` = jumlah payout agency tersebut yang belum `paid`.
- Saldo `customer:{c}:refundable` = jumlah refund visitor tersebut yang belum `paid` dan belum `cancelled`.

Jika refund dibatalkan, dana dikembalikan ke `escrow:hold` lewat entri pembalik (`REFUND:{id}:CANCEL`) dan order kembali ke `disputed` untuk diputuskan ulang. Pembatalan hanya tersedia untuk refund dari keputusan refund penuh: escrow kembali `hold` dan dispute kembali `investigating`. Refund dari keputusan pembagian dana tidak dapat dibatalkan karena sebagian dana sudah masuk antrean payout agency.

### 6.6. Pola mutasi

Setiap operasi yang mengubah status atau uang mengikuti urutan ini:

1. Buka transaksi database.
2. `SELECT ... FOR UPDATE` pada baris order, lalu baris terkait (escrow, dispute, refund, payout), selalu dalam urutan yang sama untuk mencegah deadlock.
3. Validasi transisi lewat fungsi transisi enum.
4. Tulis perubahan status.
5. Tulis entri ledger.
6. Tulis `order_events` dan `audit_logs`.
7. Masukkan job notifikasi ke tabel job.
8. Commit.

### 6.7. Dispute window dan otomatisasi

| Variabel | Default | Fungsi |
|---|---|---|
| `DISPUTE_WINDOW_HOURS` | 24 | Rentang waktu setelah `completed_at` saat dispute masih bisa dibuka |
| `AUTO_CONFIRM_HOURS` | 72 | Order `completed_by_agency` yang tidak dikonfirmasi visitor otomatis menjadi `completed` |
| `CONTRACT_AGENCY_SIGN_HOURS` | 48 | Batas waktu agency menandatangani kontrak |
| `PAYMENT_EXPIRY_MINUTES` | 1440 | Masa berlaku VA dan GoPay |
| `PLATFORM_FEE_BPS` | 500 | Fee platform dalam basis poin |

Saat auto-release membuat payout, rekening tujuan diambil dari rekening utama agency yang terverifikasi. Jika agency belum punya rekening terverifikasi, payout tetap dibuat dengan status `queued` tanpa rekening, ditandai "butuh rekening", dan agency diberi notifikasi. Admin tidak bisa menandai paid sebelum rekening tersedia. Aturan yang sama berlaku untuk refund kepada visitor.

### 6.8. Kode dan identitas

| Identitas | Format |
|---|---|
| `orders.code` | `PBT-YYMMDD-XXXXXX` (6 karakter alfanumerik huruf besar acak) |
| `contracts.contract_no` | `CTR-YYMMDD-XXXXXX` |
| `workers.public_id` | 8 karakter dari alfabet tanpa karakter ambigu |
| Midtrans `order_id` | `{orders.code}-{nomor_attempt}` |

URL publik dan URL milik user memakai kode, bukan ID numerik (perbaikan B10).

## 7. Integrasi Midtrans

### 7.1. Charge

- Endpoint Core API `POST /v2/charge` dengan Basic Auth Server Key. Server Key hanya dipakai untuk otentikasi API, sedangkan Signature Secret Key hanya untuk verifikasi notifikasi.
- Variabel lingkungan: `MIDTRANS_IS_PRODUCTION`, `MIDTRANS_MERCHANT_ID`, `MIDTRANS_CLIENT_KEY`, `MIDTRANS_SERVER_KEY`, `MIDTRANS_SIGNATURE_SECRET_KEY`, `MIDTRANS_SANITIZE`, `MIDTRANS_3DS`. `MIDTRANS_SANITIZE` memotong data pelanggan sesuai batas panjang field Midtrans sebelum dikirim. `MIDTRANS_MERCHANT_ID`, `MIDTRANS_CLIENT_KEY`, dan `MIDTRANS_3DS` disiapkan untuk pembayaran kartu dan belum dipakai selama metode pembayaran hanya VA dan GoPay. Base URL sandbox atau production diatur lewat konfigurasi.
- Payload berisi `transaction_details` (order_id, gross_amount), `customer_details`, `item_details`, `custom_expiry`, dan `bank_transfer.bank` atau `gopay`.
- Setiap charge membuat baris `payment_attempts` baru dengan nomor attempt berurutan. Baris `payments` (satu per order) menunjuk attempt aktif.
- Mengganti metode bayar: attempt aktif dibatalkan via `POST /v2/{order_id}/cancel`, lalu attempt baru dibuat.
- Timeout HTTP 30 detik, dengan retry eksponensial maksimal 3 kali hanya untuk error jaringan dan 5xx.

### 7.2. Webhook `POST /api/payment/midtrans/notification`

1. Parse JSON. Payload tidak valid dibalas 400.
2. Verifikasi `signature_key = SHA512(order_id + status_code + gross_amount + signature_secret_key)` dengan perbandingan waktu-konstan. Sejak 28 Oktober 2026 Midtrans memakai Signature Secret Key, bukan Server Key, untuk tanda tangan notifikasi. Jika `MIDTRANS_SIGNATURE_SECRET_KEY` kosong, aplikasi memakai Server Key (nilai keduanya sama sampai merchant membuat ulang salah satunya). Signature salah dibalas 401 dan dicatat.
3. Cari attempt berdasarkan `midtrans_order_id` (bukan parsing regex). Attempt tidak ditemukan dibalas 404.
4. Simpan payload mentah ke `payment_callbacks` (append-only).
5. Proses status di dalam transaksi dengan lock pada order:
   - `capture` dengan `fraud_status=accept`, atau `settlement`: jika `gross_amount` sama dengan `orders.total_idr`, jalankan transisi ke `paid_escrow`, buat escrow, dan tulis ledger settlement. Jika berbeda, attempt menjadi `amount_mismatch` dan admin diberi peringatan.
   - `pending`: perbarui status attempt.
   - `expire`, `cancel`, `deny`: jika ini attempt aktif dan order masih `pending_payment`, order menjadi `cancelled`. Attempt lama yang sudah diganti cukup dicatat.
   - `refund`, `chargeback`: catat di audit log dan beri peringatan admin.
6. Callback berulang dengan status yang sama tidak mengubah apa pun dan dibalas 200.
7. Error sementara (database, lock timeout) dibalas 500 agar Midtrans mengirim ulang (perbaikan B3).

### 7.3. Rekonsiliasi

- Job berjalan setiap 15 menit: attempt `pending` yang berumur lebih dari 30 menit dicek lewat `GET /v2/{order_id}/status`, lalu hasilnya diproses dengan jalur yang sama seperti webhook.
- Job harian memeriksa invarian ledger (bagian 6.5) dan menampilkan selisih di dashboard admin.

## 8. Skema Database Baru

Konvensi:
- Primary key `BIGINT GENERATED ALWAYS AS IDENTITY`.
- Waktu bertipe `TIMESTAMPTZ` dan disimpan dalam UTC. Tampilan memakai zona `Asia/Jakarta`.
- Nominal bertipe `BIGINT` dengan `CHECK (amount >= 0)`.
- Status disimpan sebagai `TEXT` dengan `CHECK` terhadap daftar nilai yang valid.

| Tabel | Kolom utama | Catatan |
|---|---|---|
| `users` | name, email (unik, citext), phone (unik), password_hash, address, status, primary_bank_account_id, onboarded_at, last_login_at | |
| `roles` | code (`admin`/`agency`/`visitor`, unik), label | Perbaikan B5 |
| `user_roles` | user_id, role_id | PK gabungan |
| `sessions` | id, data, expiry_date | Kolom mengikuti skema tower-sessions-sqlx-store |
| `locations` | city, slug (unik), province, district, postal_code, latitude, longitude | |
| `service_categories` | code, name, slug, description, icon, sort_order, is_active | |
| `service_skills` | category_id, name, sort_order, is_active | |
| `agencies` | user_id (unik), company_name, description, business_license_no, tax_id, phone, address, location_id, primary_bank_account_id, verification_status, verified_at, verified_by, rejection_reason, rating_avg, orders_completed_count | |
| `bank_accounts` | user_id atau agency_id (tepat salah satu, dijaga CHECK), bank_code, bank_name, account_no, account_name, verified_status, verified_at, verified_by, admin_note, deleted_at | Soft delete |
| `workers` | public_id (unik), agency_id, category_id, location_id, name, gender, birth_date, photo_path, bio, experience_years, is_available, is_active, verification_status, verified_at, verified_by, rejection_reason, rating, total_reviews, total_completed_orders, min_price_idr | `min_price_idr` adalah cache yang diperbarui saat harga berubah |
| `worker_documents` | worker_id, document_type, document_no, file_path, issued_at, expired_at, verification_status | Dibawa dari skema lama, tanpa UI baru |
| `worker_skills` | worker_id, skill_id, is_primary, sort_order, proficiency_level, experience_years | Unik (worker_id, skill_id) |
| `worker_service_pricings` | worker_id, pricing_type, price_idr, min_order_amount_idr, min_duration, max_duration, is_default, sort_order, is_active, effective_date, expiry_date | |
| `worker_service_areas` | worker_id, location_id, is_primary, radius_km, additional_fee_idr, is_active | Unik (worker_id, location_id) |
| `contracts` | contract_no (unik), visitor_user_id, agency_id, worker_id, category_id, location_id, status, scheme, start_date, end_date, work_days, work_hours, location_address, scope_of_work, overtime_rules, terms_conditions, pricing_snapshot (JSONB), total_idr, platform_fee_idr, visitor_signed_at, agency_signed_at, rejected_reason, expires_at | `pricing_snapshot` menyimpan skema, unit, harga per unit, dan biaya area |
| `orders` | code (unik), contract_id (unik), visitor_user_id, agency_id, worker_id, category_id, status, status_before_dispute, start_date, end_date, subtotal_idr, platform_fee_idr, total_idr, currency, completed_by_agency_at, completed_at, cancelled_at, notes | Index (visitor_user_id, created_at), (agency_id, status), (worker_id, status), (status) |
| `payments` | order_id (unik), active_attempt_id, status, amount_idr, settled_at | |
| `payment_attempts` | order_id, attempt_no, midtrans_order_id (unik), transaction_id (unik), payment_type, bank, status, amount_idr, request_payload, response_payload, expires_at, processed_at, error_message | Unik (order_id, attempt_no) |
| `payment_callbacks` | attempt_id, payload (JSONB), signature_valid, received_at | Append-only |
| `escrow_holds` | order_id (unik), amount_idr, status, held_at, released_at, refunded_at | |
| `wallet_ledgers` | entry_key (unik), debit_account, credit_account, amount_idr, ref_type, ref_id, description, metadata, created_at | Index per akun. Tanpa `updated_at` |
| `disputes` | order_id, opened_by_user_id, status, complaint, decision, refund_amount_idr, release_amount_idr, resolution_note, resolved_by_user_id, resolved_at | Unique index parsial: satu dispute aktif per order |
| `dispute_evidences` | dispute_id, submitted_by_user_id, file_path, mime_type, size_bytes, description | |
| `refunds` | order_id, dispute_id, payee_user_id, bank_account_id, bank_name_snapshot, account_no_snapshot, account_name_snapshot, amount_idr, status, reason, proof_file_path, transfer_ref, paid_at, processed_by, admin_note | |
| `payouts` | order_id (unik), agency_id, bank_account_id, snapshot rekening, amount_idr, status, proof_file_path, transfer_ref, paid_at, processed_by, admin_note, failure_reason | |
| `reviews` | order_id (unik), reviewer_user_id, worker_id, rating, comment | Dibawa dari skema lama, tanpa UI baru |
| `order_events` | order_id, event_type, status_from, status_to, actor_user_id, actor_role, description, metadata | |
| `audit_logs` | action, entity_type, entity_id, actor_user_id, actor_role, before_data, after_data, ip_address, user_agent | |
| `notifications` | id (UUID), user_id, kind, data (JSONB), read_at | |
| `jobs` | id, queue, kind, payload, run_at, attempts, max_attempts, locked_at, locked_by, last_error, done_at | Diambil dengan `FOR UPDATE SKIP LOCKED` |

## 9. Halaman dan Route

| Route | Akses | Keterangan |
|---|---|---|
| `GET /` | Publik | Beranda |
| `GET /cari` | Publik | Pencarian. `/search` diarahkan dengan 301 |
| `GET /worker/{public_id}` | Publik | Profil worker |
| `GET /checkout/{public_id}` | Login | Checkout wizard (langkah via HTMX) |
| `GET/POST /login`, `/register` | Tamu | |
| `POST /logout` | Login | |
| `GET /onboarding` | Login | |
| `GET /profil` | Login | |
| `GET /notifikasi` | Login | |
| `GET/POST /pembayaran/{order_code}` | Visitor pemilik | Pilih metode dan buat tagihan |
| `GET /pembayaran/{order_code}/status` | Visitor pemilik | Partial HTMX untuk polling setiap 10 detik, mengirim `HX-Redirect` setelah lunas |
| `POST /pembayaran/{order_code}/refresh` | Visitor pemilik | Cek status ke API Midtrans |
| `POST /pesanan/{order_code}/cancel` | Visitor pemilik | Batalkan order `pending_payment` dan tagihan aktif |
| `GET/POST /checkout/{public_id}` | Visitor | Wizard 3 langkah |
| `GET /agency/contracts`, `POST /agency/contracts/{no}/sign`, `POST /agency/contracts/{no}/reject` | Agency | Antrean kontrak masuk |
| `GET /pesanan`, `/pesanan/{order_code}`, `/pesanan/{order_code}/dispute` | Visitor pemilik | |
| `GET /wallet-ledger`, `/rekening-bank` | Visitor | |
| `/agency/orders/{order_code}/start`, `/agency/orders/{order_code}/finish` (POST) | Agency | Mulai dan selesaikan pekerjaan |
| `/pesanan/{order_code}/confirm` (POST) | Visitor pemilik | Konfirmasi pekerjaan selesai |
| `/admin/disputes/{id}/investigate`, `/admin/disputes/{id}/decide`, `/admin/refunds/{id}/process|paid|cancel`, `/admin/payouts/{id}/process|paid|failed|retry` (POST) | Admin | Aksi dispute dan transfer manual |
| `GET /media/private/{folder}/{file}` | Pemilik file dan admin | Bukti dispute dan bukti transfer |
| `/agency`, `/agency/profile`, `/agency/company`, `/agency/contracts`, `/agency/workers`, `/agency/workers/create`, `/agency/workers/{public_id}/edit`, `/agency/orders`, `/agency/orders/{order_code}`, `/agency/wallet-ledger`, `/agency/bank-accounts` | Agency | |
| `/admin`, `/admin/profile`, `/admin/users`, `/admin/users/create`, `/admin/users/{id}/edit`, `/admin/agencies`, `/admin/workers`, `/admin/workers/{public_id}`, `/admin/orders`, `/admin/orders/{order_code}`, `/admin/payments`, `/admin/payments/{order_code}`, `/admin/escrow`, `/admin/disputes`, `/admin/disputes/{id}`, `/admin/refunds`, `/admin/payouts`, `/admin/bank-accounts`, `/admin/wallet-ledger`, `/admin/audit-logs` | Admin | `/admin/refund-queue` dan `/admin/payout-queue` diarahkan dengan 301 |
| `GET /api/health` | Publik | Memeriksa koneksi database |
| `POST /api/payment/midtrans/notification` | Midtrans | Dikecualikan dari CSRF |
| `GET /media/workers/{file}` | Publik | Foto tenaga kerja. Nama file acak (UUID), tipe file divalidasi dari magic bytes |
| `GET /media/...` lainnya | Sesuai kepemilikan | Bukti transfer dan bukti dispute hanya untuk pemilik dan admin (fase 4) |

Pola HTMX:
- Filter dan paginasi memakai `hx-get` dengan `hx-push-url`.
- Aksi form memakai `hx-post` yang mengembalikan potongan HTML.
- Konfirmasi aksi berisiko memakai modal Alpine.
- Halaman pembayaran memakai `hx-trigger="every 10s"` selama status masih pending.
- Upload file memakai form multipart biasa dengan progres via Alpine.

## 10. Kebutuhan Non-Fungsional

### Keamanan
- Password di-hash dengan Argon2id. Hash bcrypt lama diterima dan di-rehash.
- Cookie session `HttpOnly`, `Secure`, dan `SameSite=Lax`.
- Proteksi CSRF dengan `tower_http::csrf::CsrfLayer` berbasis header `Sec-Fetch-Site` dan `Origin` (skema yang sama dengan Go 1.25), ditambah cookie session `SameSite=Lax`. Webhook server-ke-server tetap diterima karena tidak membawa kedua header tersebut.
- Header keamanan: CSP, HSTS, X-Frame-Options, Referrer-Policy.
- Otorisasi kepemilikan diperiksa di service, bukan hanya di route.
- Upload divalidasi dengan magic bytes, diberi nama acak, dan disimpan di luar web root.
- Rate limit untuk login, registrasi, charge, dan webhook.
- Secret hanya berasal dari environment variable dan tidak pernah ditulis ke log.

### Konkurensi
- Seluruh mutasi uang mengikuti pola 6.6.
- Uji konkurensi: 50 callback settlement paralel untuk satu order menghasilkan tepat satu escrow dan satu entri ledger.

### Performa
- Halaman katalog p95 di bawah 150 ms dan webhook p95 di bawah 100 ms pada VPS 2 vCPU / 2 GB dengan 10 ribu worker.
- Konsumsi memori aplikasi saat idle di bawah 100 MB.

### Ketersediaan dan operasional
- Graceful shutdown: job yang sedang berjalan diselesaikan atau dilepas kembali ke antrean.
- Migrasi database berjalan otomatis saat start, dengan penguncian agar tidak berjalan ganda.
- Log terstruktur JSON via `tracing` dengan request ID.
- Backup PostgreSQL harian lewat `pg_dump` dengan retensi 14 hari.

### Lokalisasi
- Seluruh teks antarmuka dalam Bahasa Indonesia.
- Uang ditampilkan sebagai `Rp 1.000.000`.
- Tanggal ditampilkan sebagai `Senin, 17 Feb 2026`, dengan zona waktu `Asia/Jakarta`.

## 11. Arsitektur Teknis

### 11.1. Workspace

```
Cargo.toml
rust-toolchain.toml
crates/
  domain/     enum status dan transisi, MoneyIdr, perhitungan harga, aturan ledger, tanpa I/O
  db/         pool SQLx, repository, transaksi, penulisan ledger
  midtrans/   client Core API, tipe request/response, verifikasi signature
  jobs/       antrean job Postgres, scheduler, handler job
  web/        router Axum, handler, extractor auth/role, session, template Askama
  app/        binary `pembantu`: konfigurasi, logging, subcommand serve/migrate/seed/import-legacy
migrations/
templates/
static/
docs/
Dockerfile
docker-compose.yml
.env.example
```

Binary utama `pembantu` memiliki subcommand `serve` (HTTP + scheduler + worker), `migrate`, `seed`, dan `import-legacy`.

### 11.2. Crate

| Kebutuhan | Crate |
|---|---|
| Runtime dan HTTP | tokio, axum, axum-extra, tower, tower-http |
| Template | askama |
| Database | sqlx (postgres, runtime-tokio, tls-rustls, chrono, json, migrate) |
| Session | tower-sessions, tower-sessions-sqlx-store |
| Password | argon2, bcrypt |
| Validasi | validasi manual di crate `domain` (tanpa crate tambahan) |
| HTTP client | reqwest (rustls) |
| Kriptografi | sha2, subtle, rand |
| Serialisasi | serde, serde_json |
| Waktu | chrono, chrono-tz |
| Error | thiserror, anyhow (hanya di binary) |
| Konfigurasi | variabel lingkungan via `std::env`, `.env` lokal via dotenvy |
| Log | tracing, tracing-subscriber |
| Rate limit | tower_governor |
| Penyimpanan file | object_store |
| Scheduler | tokio-cron-scheduler |
| Testing | sqlx::test, wiremock, proptest, tower::ServiceExt |

Versi crate dikunci di `Cargo.lock` dan diperbarui dengan sengaja.

### 11.3. Frontend

- Tailwind CSS v3 dikompilasi dengan Tailwind standalone CLI di tahap build Docker, tanpa Node di image akhir.
- HTMX dan Alpine.js disajikan dari folder `static/` (vendored), tidak dari CDN.
- Aset statis diberi hash di nama file dan disajikan dengan header cache panjang.

### 11.4. Job dan scheduler

| Job | Jadwal |
|---|---|
| Auto-confirm order `completed_by_agency` | Setiap 15 menit |
| Auto-release escrow order `completed` | Setiap 15 menit |
| Kedaluwarsa kontrak | Setiap 15 menit |
| Rekonsiliasi status Midtrans | Setiap 15 menit |
| Pemeriksaan invarian ledger | Setiap hari pukul 02:00 WIB |
| Pengiriman notifikasi | Event-driven lewat tabel `jobs` |

Setiap job idempoten dan aman dijalankan lebih dari satu instance karena memakai `FOR UPDATE SKIP LOCKED`.

### 11.5. Deploy

- Dockerfile multi-stage: `rust:1.100.1` (build dengan `cargo-chef` untuk cache) dan Tailwind CLI, lalu image akhir `gcr.io/distroless/cc-debian12` yang berisi binary, template, dan aset.
- `docker-compose.yml` berisi `app`, `postgres:17`, dan `caddy` sebagai reverse proxy dengan TLS otomatis.
- Volume persisten untuk data PostgreSQL dan folder upload.
- Variabel lingkungan didokumentasikan di `.env.example`.

## 12. Migrasi Data dari Laravel

Dijalankan oleh subcommand `import-legacy --source <DATABASE_URL_LAMA>`:

1. Baca dari database Laravel (read-only) dan tulis ke database baru dalam satu transaksi per tabel. Urutan: master data → users dan roles → agencies → bank accounts → workers beserta relasinya → contracts → orders → payments dan attempts → escrow → ledger → disputes → refunds → payouts → events → audit → notifications.
2. Pemetaan:
   - `roles.name` → `roles.code`.
   - Hash password bcrypt dipindahkan apa adanya.
   - `bank_accounts.owner_type` kelas PHP → `user`/`agency`.
   - Status payout `released` yang tidak valid → `queued`.
   - Akun ledger lama (`escrow_hold`, `agency_{id}_payable`, `customer_{id}_refundable`, `cash_bank`) → format akun baru.
   - Kode order dan kontrak lama dipertahankan.
   - `public_id` worker dipertahankan. Worker tanpa `public_id` dibuatkan yang baru.
3. File upload disalin dari `storage/app/public` ke penyimpanan baru. Foto tenaga kerja diberi nama UUID baru setelah format diverifikasi dari isi file, dan foto berupa tautan eksternal tidak disalin.
4. Laporan migrasi: jumlah baris per tabel di sumber dan tujuan, baris yang dilewati beserta alasannya, dan hasil pemeriksaan invarian ledger.
5. Untuk data historis yang ledger-nya tidak lengkap (akibat B2 dan B3), dibuat entri penyesuaian berprefiks `MIGRATION:` agar invarian terpenuhi, dan setiap penyesuaian dicantumkan di laporan.
6. Bisa dijalankan berulang kali (dry-run dan import ulang ke database kosong) sebelum cutover.

Sesuai D13, implementasi fase 6 hanya membawa master data, pengguna dan peran, agency, rekening bank, serta tenaga kerja beserta skill, harga, area, dan foto. Langkah transaksi, ledger, dan penyesuaian `MIGRATION:` di atas tidak dijalankan. Sumber harus berupa PostgreSQL. ID lama dipertahankan, telepon kosong atau ganda diganti sementara dengan `legacy-{id}`, dan import ditolak bila ada email tidak valid atau ganda. Langkah operasional ada di `docs/DEPLOY.md`.

## 13. Rencana Pengujian

| Lapisan | Cakupan |
|---|---|
| Unit (`domain`) | Semua transisi valid dan tidak valid untuk setiap state machine, perhitungan harga dan pembulatan, pembagian parsial |
| Property-based (`proptest`) | Rangkaian operasi acak pada order tidak pernah melanggar invarian ledger |
| Integrasi (`sqlx::test`) | Setiap service dengan database nyata, termasuk uji konkurensi callback dan resolusi dispute paralel |
| Midtrans (`wiremock`) | Charge, cancel, cek status, webhook dengan signature valid/invalid, nominal tidak cocok, dan callback ganda |
| HTTP (router + `tower::ServiceExt`) | Otorisasi setiap route per role, CSRF, alur checkout sampai payout |
| Migrasi | Import dump database Laravel contoh, lalu cocokkan jumlah baris dan invarian |
| Manual | Uji end-to-end dengan Midtrans sandbox sebelum cutover |

CI menjalankan `cargo fmt --check`, `cargo clippy -D warnings`, dan `cargo test` dengan layanan PostgreSQL.

## 14. Fase Pengerjaan

| Fase | Isi | Kriteria selesai | Perkiraan |
|---|---|---|---|
| 0 | PRD disetujui, tag `laravel-final` dibuat, kode Laravel dihapus dari branch kerja | PRD disetujui | 1 minggu |
| 1 | Fondasi: workspace, konfigurasi, migrasi skema, auth/session/role, layout dan komponen UI, Docker | Login, registrasi, dan profil berjalan di Docker lokal | 1–2 minggu |
| 2 | Katalog publik, CRUD worker agency, verifikasi agency dan worker oleh admin, rekening bank | Worker yang dibuat agency tampil di katalog setelah diverifikasi | 2 minggu |
| 3 | Kontrak, tanda tangan dua pihak, order, charge Midtrans, webhook, rekonsiliasi, escrow dan ledger settlement | Pembayaran sandbox mengubah order ke `paid_escrow` dengan ledger benar | 2 minggu |
| 4 | Lifecycle order, auto-confirm, auto-release, dispute (empat keputusan), refund dan payout manual | Semua skenario state machine lolos uji integrasi | 2 minggu |
| 5 | Panel admin lengkap, notifikasi, audit log, dashboard | Paritas halaman dengan versi Laravel | 1–2 minggu |
| 6 | Importer data legacy, uji end-to-end, hardening keamanan, deploy VPS, cutover | Data produksi termigrasi dan aplikasi live | 1–2 minggu |

Total perkiraan 10–13 minggu. Setiap fase selesai dengan commit dan push ke branch kerja.

## 15. Rencana Cutover

1. Siapkan VPS dan jalankan import ke database staging dari salinan database produksi. Periksa laporan migrasi.
2. Uji end-to-end di staging dengan Midtrans sandbox.
3. Pada hari H: aktifkan mode pemeliharaan di versi Laravel, tunggu sampai tidak ada callback Midtrans yang tertunda, ambil dump final, lalu jalankan import.
4. Ubah Payment Notification URL di dashboard Midtrans ke endpoint baru.
5. Arahkan DNS ke VPS baru dan pantau log serta dashboard rekonsiliasi selama 48 jam.
6. Rencana mundur: database Laravel tidak diubah selama cutover, sehingga DNS dan URL notifikasi Midtrans bisa dikembalikan dalam hitungan menit.

Karena database Replit hanya berisi data uji (D7), langkah 1 dan 3 boleh diganti dengan inisialisasi database bersih (`migrate` lalu `seed` master data dan akun admin). Importer tetap diuji pada salinan database Replit untuk memastikan ia berfungsi.

## 16. Keputusan dan Pertanyaan Terbuka

### 16.1. Keputusan final

| # | Topik | Keputusan |
|---|---|---|
| D1 | Fee saat refund penuh | Fee ikut dikembalikan, visitor menerima total penuh |
| D2 | Fee saat keputusan parsial | Fee dihitung dari bagian yang di-release saja (`fee = release × PLATFORM_FEE_BPS / 10000`) |
| D3 | Auto-confirm | 72 jam setelah agency menandai selesai, lalu dispute window 24 jam berjalan |
| D4 | Verifikasi ulang worker | Hanya perubahan nama, foto, kategori, dan dokumen. Harga, area, skill, dan ketersediaan tidak memicu verifikasi ulang |
| D5 | Pembatalan oleh visitor | Visitor boleh membatalkan order `pending_payment`. Charge Midtrans yang aktif ikut dibatalkan |
| D6 | Domain dan VPS | Domain produksi `pembantu.web.id`. Penyedia VPS dipilih sebelum fase 6 |
| D7 | Data di database Replit | Hanya data uji. Importer tetap dibangun dan diuji, tetapi cutover boleh dimulai dengan database bersih berisi master data |
| D8 | Pengujian Midtrans di fase 3 | Memakai server Midtrans tiruan (wiremock) dan simulasi webhook. Key sandbox asli diisi pemilik proyek di `.env` sebelum uji end-to-end fase 6 |
| D9 | Variabel Midtrans untuk kartu | `MIDTRANS_MERCHANT_ID`, `MIDTRANS_CLIENT_KEY`, dan `MIDTRANS_3DS` dicantumkan di konfigurasi, tetapi baru dipakai saat pembayaran kartu ditambahkan |
| D10 | Rotasi Signature Secret Key | Hanya key aktif yang diterima. Notifikasi yang gagal diverifikasi saat rotasi dipulihkan lewat job rekonsiliasi status ke API Midtrans |
| D11 | Data uji importer | Importer diuji terhadap database Laravel tiruan yang dibangun dari migration dan seeder versi `laravel-final` |
| D12 | VPS produksi | Belum tersedia. Fase 6 menyiapkan panduan deploy dan cutover yang dijalankan pemilik proyek saat VPS siap |
| D13 | Cakupan importer | Hanya master data, pengguna, agency, rekening bank, dan tenaga kerja (skill, harga, area, foto). Transaksi uji dari Laravel tidak dibawa |
| D14 | Integrasi ke `main` | Branch kerja di-merge langsung ke `main` tanpa pull request setelah fase 6 selesai |
| D15 | Kode Laravel | Kode Laravel tidak disimpan di branch aktif. Versi terakhirnya tetap bisa diambil dari commit `d7d166e` di riwayat `main` |
| D16 | Latihan import data Replit | Tidak dilakukan. Cutover dimulai dengan database bersih berisi master data dan akun admin sesuai D7 |
| D17 | Tenaga kerja tanpa foto | Ditampilkan dengan huruf inisial nama, warnanya mengikuti tema desain |
| D18 | Arah desain revamp | Gaya "Scrapbook Catatan": kertas bergaris, selotip, polaroid, sticky note, dan coretan stabilo. Judul memakai Caveat, teks memakai Patrick Hand dan Kalam. Dipilih dari 20 mockup (A–T) dan dibuat versi desktop serta mobile untuk halaman home |
| D19 | Cakupan revamp | Halaman publik dan pengunjung memakai gaya scrapbook penuh. Panel agency dan admin memakai warna dan font judul yang sama dengan tata letak lebih bersih agar tabel dan formulir tetap mudah dibaca |
| D20 | Font isi dan angka | Caveat untuk judul dan aksen, Patrick Hand untuk teks pendek, dan font sans (Nunito) untuk harga, tanggal, nomor VA, tabel, dan formulir |
| D21 | Kemiringan elemen | Kartu kandidat dan kotak langkah dibuat lurus. Selotip, polaroid, dan sticky note dekoratif di hero tetap sedikit miring |
| D22 | Nama penyedia pembayaran | Nama penyedia payment gateway (saat ini Midtrans) tidak ditampilkan di frontend, termasuk panel admin, pesan, dan notifikasi, agar penyedia bisa diganti. Akun ledger `external:midtrans` diganti `external:gateway` lewat migrasi |
| D23 | Panel agency dan admin | Panel dibuat lebih menyatu dengan gaya scrapbook, dengan tabel dan formulir tetap memakai font sans agar mudah dibaca |
| D24 | Halaman statis | Isi ditulis dalam Markdown dengan pratinjau, diubah ke HTML yang disaring di server saat disimpan. Halaman wajib (Tentang Kami, Syarat & Ketentuan, Kebijakan Privasi, Kebijakan Pembatalan & Refund, Kontak, FAQ) tidak bisa dihapus. Admin bisa menambah halaman baru |
| D25 | Testimoni | Hanya input manual admin: nama, peran, kota, bintang 1–5, kutipan, foto opsional, tampil di home, dan status publikasi |
| D26 | Penyimpanan kunci API | Kunci payment gateway dan Brevo disimpan terenkripsi AES-256-GCM di database memakai kunci induk `SETTINGS_ENCRYPTION_KEY` dari env. Panel hanya menampilkan nilai tersamar. Bila belum diisi di panel, nilai `.env` dipakai sebagai cadangan |
| D27 | Email | Dikirim lewat Brevo HTTP API secara asinkron melalui antrean outbox, untuk semua notifikasi transaksional yang sudah ada, ditambah tombol kirim email uji. Keputusan ini menggantikan pengecualian notifikasi email di bagian 2 |
| D28 | Aturan bisnis | Biaya platform, batas tanda tangan kontrak, masa berlaku pembayaran, jeda rekonsiliasi, konfirmasi otomatis, dan masa sanggah bisa diatur di panel dengan batas wajar. Perubahan berlaku untuk order baru, tercatat di audit log, dan `.env` tetap jadi cadangan |
| D29 | Isi awal halaman wajib | Draf awal Bahasa Indonesia ditulis sesuai aturan sistem yang berlaku. Teks hukum wajib ditinjau pemilik proyek sebelum live |
| D30 | Penempatan FAQ dan testimoni | Halaman `/faq` (accordion, satu terbuka dalam satu waktu) dan `/testimonials`. Slug dan URL memakai bahasa Inggris, label dan teks tetap Bahasa Indonesia. Home menampilkan 3 testimoni pilihan dan 4 FAQ teratas. Footer menautkan semua halaman statis yang dipublikasikan |
| D31 | Konfirmasi aksi penting | Dialog modal gaya scrapbook di tengah layar (latar redup, tombol konfirmasi dan Batal, Esc untuk batal) menggantikan `confirm()` bawaan browser untuk semua aksi hapus dan aksi yang tidak dapat dibatalkan |
| D32 | Konversi gambar upload | Semua gambar upload (foto tenaga kerja, testimoni, branding, bukti transfer, bukti dispute) dikonversi otomatis ke WebP lossy, diperkecil maksimal 1600px, metadata EXIF/GPS dibuang. PDF disimpan apa adanya. File lama tidak dikonversi |
| D33 | Kebersihan file | File lama dihapus saat diganti atau dihapus dari panel, file baru dihapus bila transaksi gagal, dan job terjadwal menghapus file di storage yang tidak dirujuk database setelah masa tenggang 24 jam |
| D34 | Verifikasi ulang webhook pembayaran | Setelah signature valid, status transaksi diambil ulang dari API status payment gateway dan hanya hasil API yang dipakai untuk mengubah status. Bila API tidak bisa dihubungi, webhook membalas 5xx agar dikirim ulang |
| D35 | Lupa password | Reset lewat link email sekali pakai yang berlaku 60 menit. Token disimpan sebagai hash SHA-256, dibatasi laju per IP dan per email, respons sama untuk email terdaftar maupun tidak, dan semua sesi lain dikeluarkan setelah password diganti |
| D36 | Verifikasi email | Wajib sebelum transaksi: akun bisa login dan melihat-lihat, tetapi visitor harus terverifikasi sebelum membuat kontrak dan agency sebelum menambah tenaga kerja atau menyetujui kontrak. Link berlaku 48 jam dan bisa dikirim ulang. Akun yang sudah ada sebelum fitur ini dianggap terverifikasi |
| D37 | Batas ukuran foto | Foto upload maksimal 10 MB karena selalu dikonversi ke WebP kecil di server. Dokumen bukti (termasuk PDF) tetap maksimal 5 MB |
| D38 | SEO teknis | `/robots.txt` dan `/sitemap.xml` dibuat dinamis dari pengaturan situs. Bila situs diatur tidak boleh diindeks, robots.txt menolak semua crawler |
| D39 | Paginasi panel admin | Daftar order, pembayaran, escrow, pengguna, audit log, dan wallet ledger memakai paginasi dengan filter yang tetap terbawa antar halaman |
| D40 | Tema email | Tetap kartu polos versi awal. Yang dibenahi: label tombol sesuai aksi (Verifikasi email, Atur ulang kata sandi, Lihat detail) dan teks footer sesuai alasan email dikirim |
| D41 | Tipografi email | Font sans bawaan perangkat yang tebal untuk judul, dengan efek stabilo kuning pada nama situs agar tampil sama di semua aplikasi email |
| D42 | Header email | Selalu teks nama situs, tanpa gambar logo |
| D43 | Verifikasi oleh admin | Daftar Pengguna menampilkan status verifikasi email dan bisa difilter. Admin bisa menandai email terverifikasi lewat dialog konfirmasi dan tercatat di audit log. Tab Email di pengaturan menyediakan pratinjau semua template email |
| D44 | Link cadangan email | Setiap email yang memiliki tombol aksi juga menampilkan link lengkap di bawah tombol, agar tetap bisa dibuka bila tombol tidak tampil di aplikasi email |
| D45 | Notifikasi hasil verifikasi | Agency diberi tahu saat profil agency atau tenaga kerjanya disetujui atau ditolak, dan pemilik rekening diberi tahu saat rekening bank disetujui atau ditolak. Notifikasi penolakan menyertakan alasan dari admin |
| D46 | Notifikasi tugas admin | Admin diberi tahu saat ada agency, tenaga kerja, atau rekening bank baru yang menunggu verifikasi, saat refund hasil dispute siap ditransfer, dan saat payout agency masuk antrean transfer. Halaman katalog email di panel mendaftar semua email per penerima |
| D47 | Isi email lebih rinci | Dispute diputuskan menyebut hasil dan nominal refund atau payout, dispute dibuka menyertakan cuplikan keluhan, dana ditransfer menyebut jenis transfer, dan konfirmasi otomatis menyebut kapan dana diteruskan |
| D48 | Switch per jenis email | Tab Email di pengaturan memiliki switch on/off untuk setiap jenis email notifikasi, berlaku untuk semua penerimanya. Jenis yang dimatikan tidak dikirim lewat email, tetapi notifikasi lonceng di panel tetap muncul. Switch global tetap mematikan semua email notifikasi. Email verifikasi dan reset kata sandi selalu aktif dan tidak bisa dimatikan. Perubahan tercatat di audit log |
| D49 | Keamanan akun admin | Tidak memakai verifikasi dua langkah dan tidak mengirim email peringatan login. Setiap login berhasil dan gagal (untuk email yang terdaftar) dicatat di audit log beserta alamat IP |
| D50 | Ekspor CSV | Panel admin menyediakan unduhan CSV untuk wallet ledger, order, pembayaran, refund, payout, dan audit log sesuai filter yang aktif. Setiap unduhan tercatat di audit log. Nilai yang diawali karakter rumus spreadsheet diberi awalan petik agar aman dibuka di Excel |
| D51 | Pemindaian dependensi | CI menjalankan cargo audit untuk mendeteksi dependensi dengan kerentanan keamanan yang sudah diumumkan |
| D52 | Pola filter dan navigasi panel | Mengacu halaman Order: tab status diganti dropdown, dropdown dan tanggal langsung memuat ulang tanpa tombol Terapkan, kolom pencarian selebar layar, dan di mobile filter disembunyikan di balik tombol Filter dengan kolom berpasangan 50:50. Semua daftar (termasuk verifikasi) menampilkan semua data secara bawaan. Tombol verifikasi menyesuaikan status: Menunggu (Verifikasi dan Tolak), Terverifikasi (Cabut verifikasi), Ditolak (Verifikasi). Sidebar mobile bisa dibuka dan ditutup (tombol, latar gelap, Esc), bisa di-scroll, dan mengunci scroll halaman saat terbuka |
| D53 | Teks hero beranda dan baris ekspor | Judul dan deskripsi hero beranda diatur di tab Beranda pada Pengaturan dengan markdown sederhana: **teks** menjadi stabilo kuning, _teks_ menjadi lingkaran merah, baris kosong menjadi baris baru, dan markup lain termasuk HTML ditampilkan sebagai teks biasa. Pratinjau berubah langsung saat mengetik. Kolom kosong kembali ke teks bawaan. Tombol Unduh CSV berada satu baris dengan tombol Filter di mobile |
| D54 | Kartu foto hero dan tombol CSV | Dua kartu polaroid di samping hero beranda diatur di tab Beranda: gambar (dikonversi ke WebP), nama maksimal 24 karakter, dan rating bintang 0 sampai 5 dengan satu desimal (koma atau titik diterima). Kartu yang namanya kosong otomatis menampilkan tenaga kerja unggulan, rating kosong menyembunyikan bintang, dan tanpa gambar kartu menampilkan inisial. Tombol ekspor diringkas menjadi ikon unduh dan tulisan CSV |

### 16.2. Pertanyaan terbuka

Tidak ada pertanyaan terbuka saat ini.
