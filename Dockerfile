# syntax=docker/dockerfile:1.7

# Tahap 1: siapkan cargo-chef agar dependensi di-cache terpisah dari kode aplikasi.
# rust-toolchain.toml membuat rustup memasang versi patch yang tepat (1.100.1) di dalam image.
FROM rust:1.100-slim-trixie AS chef
RUN cargo install cargo-chef --locked
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

# Tahap 2: build dependensi lalu binary rilis. SQLX_OFFLINE memakai cache query di .sqlx.
FROM chef AS builder
ENV SQLX_OFFLINE=true
COPY --from=planner /app/recipe.json recipe.json
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --bin pembantu

# Tahap 3: kompilasi Tailwind CSS dengan standalone CLI, tanpa Node.js.
FROM debian:trixie-slim AS assets
ARG TAILWIND_VERSION=3.4.17
ADD --chmod=755 https://github.com/tailwindlabs/tailwindcss/releases/download/v${TAILWIND_VERSION}/tailwindcss-linux-x64 /usr/local/bin/tailwindcss
WORKDIR /app
COPY tailwind.config.js ./
COPY assets ./assets
COPY templates ./templates
RUN tailwindcss -c tailwind.config.js -i assets/app.css -o static/dist/app.css --minify \
    && mkdir -p /app/storage

# Tahap 4: image akhir minimal. Template dan migrasi sudah tertanam di dalam binary.
FROM gcr.io/distroless/cc-debian13:nonroot
WORKDIR /app
COPY --from=builder /app/target/release/pembantu /app/pembantu
COPY static/vendor /app/static/vendor
COPY static/js /app/static/js
COPY --from=assets /app/static/dist /app/static/dist
# Folder upload dimiliki user nonroot agar volume yang dipasang di sini bisa ditulis aplikasi.
COPY --from=assets --chown=nonroot:nonroot /app/storage /app/storage
ENV APP_ENV=production \
    APP_BIND=0.0.0.0:8080 \
    STATIC_DIR=/app/static \
    STORAGE_DIR=/app/storage
EXPOSE 8080
USER nonroot
HEALTHCHECK --interval=30s --timeout=10s --start-period=30s --retries=3 CMD ["/app/pembantu", "healthcheck"]
ENTRYPOINT ["/app/pembantu"]
CMD ["serve"]
