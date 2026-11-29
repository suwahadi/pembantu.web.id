use db::PgPool;
use db::content::{FaqSeed, SystemPageSeed};
use domain::content::SystemPage;

use crate::markdown;

const STARTER_FAQS: [(&str, &str); 8] = [
    (
        "Apa itu pembayaran escrow?",
        "Escrow berarti uang Anda **ditahan platform**, bukan langsung dikirim ke agency. Dana baru diteruskan ke agency setelah pekerjaan selesai dan masa sanggah berakhir.",
    ),
    (
        "Bagaimana agency diverifikasi?",
        "Admin memeriksa dokumen usaha dan rekening setiap agency sebelum agency boleh menawarkan tenaga kerja. Profil tenaga kerja juga ditinjau sebelum tampil di katalog.",
    ),
    (
        "Metode pembayaran apa saja yang tersedia?",
        "Virtual Account BCA, BNI, BRI, Mandiri, Permata, dan GoPay. Tagihan berlaku sampai batas waktu yang tertera di halaman pembayaran.",
    ),
    (
        "Kapan saya membayar?",
        "Setelah agency **menyetujui kontrak**. Anda tidak perlu membayar apa pun saat mengajukan kontrak.",
    ),
    (
        "Bagaimana jika tenaga kerja tidak datang atau pekerjaan tidak sesuai?",
        "Ajukan sanggahan lewat halaman pesanan dan lampirkan bukti. Admin akan meninjau dan dapat mengembalikan dana penuh atau sebagian.",
    ),
    (
        "Apakah saya bisa membatalkan pesanan?",
        "Pesanan yang masih menunggu pembayaran bisa dibatalkan kapan saja. Setelah dibayar, gunakan sanggahan bila ada masalah. Lihat Kebijakan Pembatalan & Refund untuk detailnya.",
    ),
    (
        "Berapa lama dana refund masuk ke rekening saya?",
        "Refund ditransfer admin ke rekening yang Anda daftarkan, biasanya pada hari kerja berikutnya setelah keputusan sanggahan.",
    ),
    (
        "Bagaimana cara mendaftar sebagai agency?",
        "Pilih jenis akun **Agency** saat mendaftar, lengkapi profil perusahaan dan rekening bank, lalu tunggu verifikasi admin.",
    ),
];

fn system_markdown(page: SystemPage) -> &'static str {
    match page {
        SystemPage::About => include_str!("../content/tentang-kami.md"),
        SystemPage::Terms => include_str!("../content/syarat-ketentuan.md"),
        SystemPage::Privacy => include_str!("../content/kebijakan-privasi.md"),
        SystemPage::Refund => include_str!("../content/kebijakan-pembatalan-refund.md"),
        SystemPage::Contact => include_str!("../content/kontak.md"),
        SystemPage::Faq => include_str!("../content/faq.md"),
    }
}

pub async fn ensure_content(pool: &PgPool) -> Result<(), db::DbError> {
    let pages: Vec<SystemPageSeed> = SystemPage::ALL
        .into_iter()
        .enumerate()
        .map(|(position, page)| SystemPageSeed {
            slug: page.slug(),
            title: page.title(),
            body_markdown: system_markdown(page),
            body_html: markdown::render(system_markdown(page)),
            sort_order: i32::try_from(position).unwrap_or(i32::MAX),
        })
        .collect();
    db::content::ensure_system_pages(pool, &pages).await?;
    let faqs: Vec<FaqSeed> = STARTER_FAQS
        .iter()
        .map(|(question, answer)| FaqSeed {
            question,
            answer_markdown: answer,
            answer_html: markdown::render(answer),
        })
        .collect();
    db::content::ensure_starter_faqs(pool, &faqs).await
}
