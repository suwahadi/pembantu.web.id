# Panduan Deploy dan Cutover

Panduan ini dijalankan pemilik proyek saat VPS produksi siap (keputusan D12). Semua perintah dijalankan di VPS sebagai user biasa yang tergabung dalam grup `docker`, dari folder repo hasil `git clone`.

## 1. Kebutuhan

| Komponen | Minimum | Catatan |
|---|---|---|
| VPS | 2 vCPU, 4 GB RAM, 40 GB SSD | Ubuntu 24.04 LTS atau Debian 13 |
| Docker | Docker Engine 27+ dengan plugin `docker compose` | Pasang dari repo resmi Docker |
| Domain | Record DNS `A` (dan `AAAA` bila ada IPv6) ke IP VPS | Caddy menerbitkan sertifikat TLS otomatis |
| Port | 22, 80, 443 terbuka | 80 dibutuhkan untuk validasi ACME |
| Midtrans | Akun produksi aktif | Server Key dan Signature Secret Key produksi |

Kompilasi Rust mode release dengan LTO butuh RAM cukup besar. Untuk VPS 2 GB, tambahkan swap 4 GB sebelum build:

```bash
sudo fallocate -l 4G /swapfile && sudo chmod 600 /swapfile
sudo mkswap /swapfile && sudo swapon /swapfile
echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab
```

## 2. Persiapan server

```bash
sudo apt update && sudo apt upgrade -y
sudo ufw allow OpenSSH && sudo ufw allow 80/tcp && sudo ufw allow 443/tcp && sudo ufw enable
git clone https://github.com/suwahadi/pembantu.web.id.git
cd pembantu.web.id
git checkout <branch-atau-tag-rilis>
```

## 3. Konfigurasi `.env`

```bash
cp .env.example .env
chmod 600 .env
```

Nilai yang wajib diubah untuk produksi:

| Variabel | Nilai produksi |
|---|---|
| `APP_ENV` | `production` |
| `POSTGRES_PASSWORD` | Password acak panjang, misalnya hasil `openssl rand -base64 32` |
| `DOMAIN` | `pembantu.web.id` |
| `ADMIN_EMAIL`, `ADMIN_PHONE`, `ADMIN_PASSWORD` | Akun admin pertama. Hapus `ADMIN_PASSWORD` dari `.env` setelah akun dibuat |
| `SETTINGS_ENCRYPTION_KEY` | Hasil `openssl rand -base64 32`. Wajib agar kunci rahasia bisa disimpan dari panel admin |
| `MIDTRANS_IS_PRODUCTION` | `true` |
| `MIDTRANS_SERVER_KEY` | Server Key produksi |
| `MIDTRANS_SIGNATURE_SECRET_KEY` | Signature Secret Key produksi |
| `MIDTRANS_MERCHANT_ID`, `MIDTRANS_CLIENT_KEY` | Diisi untuk kelengkapan, belum dipakai (D9) |
| `BACKUP_KEEP_DAYS` | Lama penyimpanan backup lokal, bawaan 14 hari |

`DATABASE_URL`, `APP_BIND`, dan `TRUST_PROXY` diisi otomatis oleh `docker-compose.yml`. Aturan bisnis (`PLATFORM_FEE_BPS`, `AUTO_CONFIRM_HOURS`, `DISPUTE_WINDOW_HOURS`, dan lainnya) memakai nilai bawaan di `.env.example` kecuali ada keputusan lain.

### 3.1. Pengaturan dari panel admin

Menu **Pengaturan** (`/admin/settings`) mengatur identitas situs, SEO, kontak, payment gateway, email, dan aturan bisnis. Nilai yang disimpan di panel diutamakan di atas `.env` dan langsung berlaku tanpa restart. Nilai `.env` dipakai sebagai cadangan selama kolom di panel kosong.

- Kunci rahasia (Server Key, Signature Secret Key, API key Brevo) disimpan terenkripsi AES-256-GCM dengan `SETTINGS_ENCRYPTION_KEY` dan tidak pernah ditampilkan ulang, hanya empat karakter terakhirnya.
- Jika `SETTINGS_ENCRYPTION_KEY` hilang atau diganti, kolom rahasia tampil sebagai "nilai tersimpan tidak bisa dibuka". Isi ulang kuncinya dari panel.
- Perubahan aturan bisnis berlaku untuk kontrak dan pembayaran baru. Setiap penyimpanan tercatat di Audit Log dengan nilai rahasia disamarkan.

### 3.2. Email Brevo

1. Buat API key di Brevo (menu SMTP & API, tab API Keys).
2. Verifikasi domain atau alamat pengirim di Brevo (menu Senders, Domains & Dedicated IPs). Email dari alamat yang belum terverifikasi akan ditolak.
3. Isi tab **Email** di panel: aktifkan, tempel API key, nama dan alamat pengirim, lalu tekan **Kirim email uji**.
4. Status antrean (menunggu, terkirim, dilewati atau gagal) tampil di tab yang sama. Saat Brevo tidak bisa dihubungi, email dicoba ulang dengan jeda bertahap sampai satu jam.
5. Isi **URL situs** di tab Umum (misalnya `https://pembantu.web.id`) agar link di email, sitemap, dan robots.txt memakai domain yang benar.

Setelah email aktif, dua fitur akun ikut berjalan:

- **Lupa kata sandi** (`/forgot-password`): link sekali pakai berlaku 60 menit. Setelah kata sandi diganti, semua sesi lain pengguna itu otomatis keluar.
- **Verifikasi email**: pendaftar baru menerima link verifikasi (berlaku 48 jam). Visitor belum bisa membuat kontrak dan agency belum bisa menambah tenaga kerja atau menyetujui kontrak sebelum email terverifikasi. Akun yang sudah ada, akun buatan admin, dan akun hasil import dianggap terverifikasi. Selama email nonaktif, aturan ini tidak diberlakukan.

## 4. Build dan jalankan

```bash
docker compose build
docker compose up -d db
```

Langkah berikutnya bergantung pada sumber data:

- Database bersih (diizinkan oleh D7): `docker compose run --rm app seed`.
- Dengan data lama: ikuti bagian 6 terlebih dahulu, lalu jalankan `seed` setelah import.

Setelah itu jalankan seluruh stack:

```bash
docker compose up -d
docker compose ps
```

Status `app` harus `healthy`. Health check memanggil `pembantu healthcheck`, yang memeriksa `GET /api/health` termasuk koneksi database. Migrasi berjalan otomatis setiap kali aplikasi start.

Cek dari luar:

```bash
curl -fsS https://pembantu.web.id/api/health
```

## 5. Konfigurasi Midtrans

Di Dashboard Midtrans produksi, menu Settings, Payment:

1. **Payment Notification URL**: `https://pembantu.web.id/api/payment/notification` (tampil juga di tab Payment Gateway pada panel). Alamat lama `/api/payment/midtrans/notification` tetap diterima.
2. **Finish/Unfinish/Error Redirect URL** tidak dipakai karena aplikasi memakai Core API (Virtual Account dan GoPay).
3. Aktifkan metode pembayaran: BCA VA, BNI VA, BRI VA, Mandiri Bill, Permata VA, dan GoPay.
4. Isi Server Key dan Signature Secret Key di tab **Payment Gateway** pada panel admin (langsung berlaku), atau di `.env` lalu `docker compose up -d app`.

Webhook membalas non-2xx saat signature salah (401), order tidak dikenal (404), atau terjadi gangguan (500), sehingga Midtrans mengirim ulang. IP yang terus mengirim notifikasi tidak valid dibatasi sementara (429). Pembayaran yang tertunda lebih dari `PAYMENT_RECONCILE_AFTER_MINUTES` dicek ulang otomatis ke API status Midtrans.

Uji coba setelah konfigurasi: buat satu order kecil dengan akun pengunjung uji, bayar lewat VA, pastikan status order menjadi `paid_escrow` dan entri ledger muncul di `/admin/wallet-ledger`.

## 6. Import data dari Laravel

Importer membawa master data, pengguna beserta peran, agency, rekening bank, dan tenaga kerja (skill, harga, area, foto). Transaksi tidak dibawa (D13). Importer membaca database PostgreSQL Laravel dalam satu transaksi read-only, lalu menulis ke database baru dalam satu transaksi. Database tujuan harus kosong. Jika sumber berupa MySQL, konversi dulu ke PostgreSQL dengan `pgloader`.

### 6.1. Siapkan salinan database lama

Pulihkan dump database Laravel ke database terpisah `legacy` di container PostgreSQL yang sama:

```bash
docker compose exec -T db createdb -U pembantu legacy
docker compose exec -T db pg_restore -U pembantu -d legacy --no-owner < laravel.dump
```

Untuk dump format SQL, ganti baris terakhir dengan `docker compose exec -T db psql -U pembantu -d legacy < laravel.sql`.

Salin folder `storage/app/public` dari aplikasi Laravel ke VPS, misalnya ke `/srv/legacy-public`.

### 6.2. Simulasi

```bash
docker compose run --rm -v /srv/legacy-public:/legacy:ro app import-legacy \
  --source "postgres://pembantu:<POSTGRES_PASSWORD>@db:5432/legacy" \
  --legacy-storage /legacy --dry-run
```

Ganti `<POSTGRES_PASSWORD>` dengan nilai di `.env`. Jika password berisi karakter khusus seperti `@`, `/`, atau `:`, tulis dalam bentuk URL-encoded.

Laporan menampilkan jumlah baris per tabel di sumber dan rencana tujuan, serta daftar masalah:

| Label | Arti | Tindakan |
|---|---|---|
| `MENGHAMBAT` | Data tidak bisa diimpor, misalnya email tidak valid atau dipakai dua akun | Perbaiki di database sumber, lalu ulangi simulasi. Import tidak berjalan selama label ini ada |
| `DILEWATI` | Baris tidak dibawa, misalnya agency terhapus, harga tipe `project`, nomor rekening tidak valid | Periksa apakah memang boleh ditinggalkan |
| `DISESUAIKAN` | Baris dibawa dengan perubahan, misalnya telepon kosong diganti `legacy-{id}`, `public_id` baru, foto eksternal tidak disalin | Informasikan ke pengguna terkait bila perlu |

Pengguna dengan telepon `legacy-{id}` tetap bisa login dan diminta memperbarui nomor teleponnya lewat halaman profil. Password bcrypt dari Laravel tetap berlaku dan otomatis diubah ke Argon2 saat pengguna login.

### 6.3. Import

Jalankan perintah yang sama tanpa `--dry-run`. Foto disalin ke volume upload dengan nama baru. Setelah selesai:

```bash
docker compose run --rm app seed
```

`seed` melengkapi master data dan membuat akun admin dari `.env` bila email dan teleponnya belum dipakai. Database `legacy` boleh dihapus setelah verifikasi: `docker compose exec -T db dropdb -U pembantu legacy`.

Import hanya bisa dijalankan pada database kosong. Untuk mengulang, kosongkan database tujuan:

```bash
docker compose stop app backup
docker compose exec -T db dropdb -U pembantu --force pembantu
docker compose exec -T db createdb -U pembantu pembantu
```

## 7. Hari cutover

1. Umumkan jadwal pemeliharaan ke agency dan pengguna.
2. Turunkan TTL DNS `pembantu.web.id` menjadi 300 detik sehari sebelumnya.
3. Aktifkan mode pemeliharaan di aplikasi Laravel (`php artisan down`).
4. Pastikan tidak ada pembayaran Midtrans yang masih pending di Laravel. Selesaikan atau batalkan dulu.
5. Ambil dump final database Laravel dan salin `storage/app/public`.
6. Kosongkan database tujuan bila sebelumnya dipakai untuk latihan (bagian 6.3), lalu jalankan simulasi dan import (bagian 6).
7. Jalankan `docker compose up -d` dan pastikan semua service `healthy`.
8. Ubah record DNS ke IP VPS. Tunggu Caddy menerbitkan sertifikat (cek `docker compose logs caddy`).
9. Ganti Payment Notification URL di Dashboard Midtrans ke URL baru (bagian 5).
10. Verifikasi: login admin, login satu akun agency hasil import, buka katalog dan detail tenaga kerja, lakukan satu pembayaran uji.
11. Pantau `docker compose logs -f app` dan dashboard `/admin` selama 24 jam pertama.

## 8. Rollback

Rollback dilakukan bila verifikasi di langkah 10 gagal atau ada gangguan besar di hari pertama.

1. Kembalikan record DNS ke server Laravel.
2. Kembalikan Payment Notification URL Midtrans ke URL Laravel.
3. Matikan mode pemeliharaan Laravel (`php artisan up`).
4. Hentikan aplikasi baru: `docker compose stop app caddy`.

Order dan pembayaran yang terjadi di aplikasi baru selama cutover tidak otomatis kembali ke Laravel. Catat dari `/admin/orders` dan `/admin/payments`, lalu selesaikan manual bersama pengguna terkait.

## 9. Operasional rutin

### Pembaruan aplikasi

```bash
git pull
docker compose build app
docker compose up -d app
```

Migrasi baru berjalan otomatis saat start dengan penguncian agar tidak berjalan ganda.

### Backup

Service `backup` membuat dump database (`db-*.dump`) dan arsip upload (`uploads-*.tar.gz`) ke folder `./backups` setiap `BACKUP_INTERVAL_SECONDS` detik, dan membersihkan file yang lebih tua dari `BACKUP_KEEP_DAYS` hari. Salin folder ini ke penyimpanan di luar VPS secara berkala, misalnya dengan `rclone` ke object storage.

Backup manual:

```bash
docker compose exec -T db pg_dump -U pembantu -Fc pembantu > backups/manual-$(date +%Y%m%d).dump
```

### Pemulihan

```bash
docker compose stop app backup
docker compose exec -T db pg_restore -U pembantu -d pembantu --clean --if-exists < backups/db-YYYYMMDD-HHMMSS.dump
docker volume ls | grep uploads
docker run --rm -v <nama-volume-uploads>:/uploads -v "$PWD/backups:/backups:ro" alpine \
  tar -xzf /backups/uploads-YYYYMMDD-HHMMSS.tar.gz -C /uploads
docker compose up -d app backup
```

Uji pemulihan ke VPS atau database terpisah minimal sebulan sekali.

### File upload

- Semua gambar upload (foto tenaga kerja, testimoni, branding, bukti transfer, bukti dispute) otomatis dikonversi ke WebP, diperkecil maksimal 1600px, dan metadata EXIF/GPS dibuang. PDF disimpan apa adanya. File lama tidak dikonversi.
- File lama dihapus saat diganti atau dihapus dari panel. Job di dalam binary memeriksa folder `workers`, `evidence`, `proofs`, `branding`, dan `testimonials` setiap 6 jam dan menghapus file yang tidak dirujuk database setelah berumur lebih dari 24 jam. Folder lain di `STORAGE_DIR` tidak disentuh.

### Data kedaluwarsa

Job yang sama (setiap 6 jam) menghapus token reset kata sandi dan verifikasi email yang sudah dipakai atau kedaluwarsa lebih dari 7 hari, serta catatan antrean email yang selesai lebih dari 30 hari. Isi notifikasi di lonceng tidak ikut dihapus. Statistik antrean di tab Email menghitung 30 hari terakhir.

### Ekspor dan audit

Halaman Order, Pembayaran, Wallet Ledger, Audit Log, Antrean Refund, dan Antrean Payout memiliki tombol **Unduh CSV** yang mengikuti filter aktif (maksimal 50.000 baris per unduhan). Setiap unduhan dan setiap login (berhasil maupun gagal, untuk email terdaftar) tercatat di Audit Log beserta alamat IP.

CI menjalankan `cargo audit` untuk memeriksa kerentanan dependensi. Per 30 November 2026 tidak ada kerentanan; ada dua peringatan pustaka tidak lagi dipelihara (`chrono`, `basic-toml`) yang belum memiliki pengganti resmi.

### Pemantauan

| Yang dipantau | Cara |
|---|---|
| Kesehatan service | `docker compose ps`, kolom status `healthy` |
| Log aplikasi | `docker compose logs -f app` (format JSON di produksi) |
| Kecocokan ledger | Dashboard `/admin`. Admin juga menerima notifikasi bila rekonsiliasi menemukan selisih |
| Pembayaran tertunda | `/admin/payments`, tombol cek status ke Midtrans |
| Antrean refund dan payout | `/admin/refunds` dan `/admin/payouts` |
| Sertifikat TLS | Diperbarui otomatis oleh Caddy |
| Ruang disk | `df -h` dan ukuran folder `./backups` |

### Batas laju

| Aksi | Batas |
|---|---|
| Login gagal | 5 kali per menit per IP dan email |
| Pendaftaran | 10 kali per jam per IP |
| Membuat tagihan pembayaran | 10 kali per 10 menit per pengguna |
| Notifikasi Midtrans tidak valid | 20 kali per menit per IP, setelahnya dibalas 429 |

Penghitung batas laju disimpan di memori dan kembali kosong saat aplikasi restart.
