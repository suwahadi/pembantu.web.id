# Pembantu.web.id

Marketplace jasa tenaga kerja rumah tangga dengan sistem escrow, ditulis ulang ke Rust.

- Kebutuhan produk: [docs/PRD.md](docs/PRD.md)
- Aturan pengembangan: [AGENTS.md](AGENTS.md)
- Versi Laravel sebelumnya tersedia di commit `d7d166e` pada branch `main`.

## Teknologi

- Rust 1.100.1 (edition 2024), Axum, Tokio
- PostgreSQL 16+ via SQLx (query diverifikasi saat compile, cache offline di `.sqlx/`)
- Template Askama, HTMX, Alpine.js, Tailwind CSS (standalone CLI, tanpa Node.js)

## Struktur

| Folder | Isi |
|---|---|
| `crates/domain` | Aturan bisnis murni: role, validasi akun dan tenaga kerja, uang (Rupiah), verifikasi, rekening bank, upload foto |
| `crates/db` | Pool, migrasi, repository (katalog, tenaga kerja, agency, rekening, audit), seeder |
| `crates/web` | Router, extractor auth dan role, session, handler, integration test |
| `crates/app` | Binary `pembantu` dengan subcommand `serve`, `migrate`, `seed` (`seed --demo` menambah agency dan tenaga kerja contoh) |
| `crates/testkit` | Helper integration test (dev-dependency) |
| `migrations` | Skema PostgreSQL |
| `templates` | Template HTML Askama |
| `assets`, `static` | Sumber CSS Tailwind, htmx dan Alpine.js |

## Menjalankan secara lokal

Prasyarat: Rust (rustup akan memasang versi dari `rust-toolchain.toml`), PostgreSQL, dan `make`.

```bash
cp .env.example .env
make tools
make seed
make run
```

Aplikasi berjalan di `http://127.0.0.1:8080`. Akun admin dibuat dari variabel `ADMIN_*` di `.env`.

Perintah lain:

| Perintah | Fungsi |
|---|---|
| `make css-watch` | Build ulang CSS setiap template berubah |
| `make check` | `cargo fmt --check` dan `cargo clippy -D warnings` |
| `make test` | Seluruh test, termasuk integration test dengan database |
| `make prepare` | Perbarui cache query `.sqlx/` setelah mengubah query SQL |

## Deploy dengan Docker

```bash
cp .env.example .env
docker compose up -d --build
docker compose run --rm app seed
```

Stack berisi aplikasi, PostgreSQL 17, dan Caddy dengan TLS otomatis untuk domain di variabel `DOMAIN`. Migrasi database dijalankan otomatis saat aplikasi start.

Panduan lengkap persiapan VPS, konfigurasi Midtrans, import data Laravel, cutover, rollback, backup, dan pemantauan ada di [`docs/DEPLOY.md`](docs/DEPLOY.md).

| Subcommand | Fungsi |
|---|---|
| `pembantu serve` | Server HTTP beserta job terjadwal |
| `pembantu migrate` | Jalankan migrasi database |
| `pembantu seed [--demo]` | Master data, akun admin dari `.env`, dan data demo opsional |
| `pembantu import-legacy --source <URL> [--legacy-storage <DIR>] [--dry-run]` | Import akun dan katalog dari database Laravel |
| `pembantu healthcheck` | Cek `GET /api/health`, dipakai health check Docker |
