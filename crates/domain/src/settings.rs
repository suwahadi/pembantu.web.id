use crate::validation::{char_count, is_valid_email, is_valid_phone, normalize_phone};

pub const SHORT_TEXT_MAX: usize = 120;
pub const LONG_TEXT_MAX: usize = 600;
pub const URL_MAX: usize = 300;
pub const SECRET_MAX: usize = 500;
pub const SECRET_HINT_CHARS: usize = 4;
pub const CARD_NAME_MAX: usize = 24;
pub const RATING_MAX_TENTHS: u32 = 50;
const RATING_SEPARATORS: [char; 2] = ['.', ','];
const TENTHS_PER_UNIT: u32 = 10;
const TRUE_VALUE: &str = "true";
const FALSE_VALUE: &str = "false";
const URL_SCHEMES: [&str; 2] = ["https://", "http://"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingGroup {
    General,
    Home,
    Seo,
    Contact,
    Payment,
    Email,
    Business,
}

impl SettingGroup {
    pub const ALL: [SettingGroup; 7] = [
        SettingGroup::General,
        SettingGroup::Home,
        SettingGroup::Seo,
        SettingGroup::Contact,
        SettingGroup::Payment,
        SettingGroup::Email,
        SettingGroup::Business,
    ];

    pub fn code(self) -> &'static str {
        match self {
            SettingGroup::General => "general",
            SettingGroup::Home => "home",
            SettingGroup::Seo => "seo",
            SettingGroup::Contact => "contact",
            SettingGroup::Payment => "payment",
            SettingGroup::Email => "email",
            SettingGroup::Business => "business",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SettingGroup::General => "Umum",
            SettingGroup::Home => "Beranda",
            SettingGroup::Seo => "SEO",
            SettingGroup::Contact => "Kontak",
            SettingGroup::Payment => "Payment Gateway",
            SettingGroup::Email => "Email",
            SettingGroup::Business => "Aturan Bisnis",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|group| group.code() == code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingKind {
    Text,
    LongText,
    Url,
    Email,
    Phone,
    Toggle,
    Integer { min: i64, max: i64 },
    Secret,
    Image,
    Rating,
    Choice(&'static [(&'static str, &'static str)]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKey {
    SiteName,
    SiteSlogan,
    SiteUrl,
    SiteLogo,
    SiteFavicon,
    FooterNote,
    HeroTitle,
    HeroSubtitle,
    HeroCardOnePhoto,
    HeroCardOneName,
    HeroCardOneRating,
    HeroCardTwoPhoto,
    HeroCardTwoName,
    HeroCardTwoRating,
    SeoTitle,
    SeoDescription,
    SeoKeywords,
    SeoImage,
    SeoIndexable,
    ContactEmail,
    ContactPhone,
    ContactWhatsapp,
    ContactAddress,
    ContactHours,
    SocialInstagram,
    SocialFacebook,
    SocialTiktok,
    PaymentProvider,
    PaymentProduction,
    PaymentMerchantId,
    PaymentClientKey,
    PaymentServerKey,
    PaymentSignatureKey,
    PaymentSanitize,
    PaymentThreeDs,
    EmailEnabled,
    EmailApiKey,
    EmailSenderName,
    EmailSenderAddress,
    EmailReplyTo,
    BusinessFeeBps,
    BusinessContractSignHours,
    BusinessPaymentExpiryMinutes,
    BusinessReconcileMinutes,
    BusinessAutoConfirmHours,
    BusinessDisputeWindowHours,
}

pub const PAYMENT_PROVIDERS: &[(&str, &str)] = &[("midtrans", "Midtrans (Core API)")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingSpec {
    pub key: SettingKey,
    pub code: &'static str,
    pub group: SettingGroup,
    pub label: &'static str,
    pub help: &'static str,
    pub kind: SettingKind,
}

const fn spec(
    key: SettingKey,
    code: &'static str,
    group: SettingGroup,
    label: &'static str,
    help: &'static str,
    kind: SettingKind,
) -> SettingSpec {
    SettingSpec {
        key,
        code,
        group,
        label,
        help,
        kind,
    }
}

use SettingGroup as G;
use SettingKey as K;
use SettingKind as T;

pub const SPECS: [SettingSpec; 46] = [
    spec(
        K::SiteName,
        "site.name",
        G::General,
        "Nama perusahaan",
        "Tampil di judul halaman, header, dan email.",
        T::Text,
    ),
    spec(
        K::SiteSlogan,
        "site.slogan",
        G::General,
        "Slogan",
        "Kalimat singkat di bawah nama perusahaan.",
        T::Text,
    ),
    spec(
        K::SiteUrl,
        "site.url",
        G::General,
        "URL situs",
        "Alamat utama, misalnya https://pembantu.web.id. Dipakai untuk tautan di email dan SEO.",
        T::Url,
    ),
    spec(
        K::SiteLogo,
        "site.logo",
        G::General,
        "Logo",
        "PNG, JPG, atau WebP maksimal 10 MB, otomatis dikonversi ke WebP. Kosongkan untuk logo teks.",
        T::Image,
    ),
    spec(
        K::SiteFavicon,
        "site.favicon",
        G::General,
        "Favicon",
        "Ikon kecil di tab browser. PNG persegi disarankan.",
        T::Image,
    ),
    spec(
        K::FooterNote,
        "site.footer_note",
        G::General,
        "Catatan footer",
        "Teks singkat di bagian bawah setiap halaman publik.",
        T::Text,
    ),
    spec(
        K::HeroTitle,
        "home.hero_title",
        G::Home,
        "Judul hero",
        "Teks besar di bagian atas beranda. Tulis **teks** untuk stabilo kuning dan _teks_ untuk lingkaran merah. Kosongkan untuk memakai teks bawaan.",
        T::LongText,
    ),
    spec(
        K::HeroSubtitle,
        "home.hero_subtitle",
        G::Home,
        "Deskripsi hero",
        "Paragraf di bawah judul hero. Mendukung **stabilo** dan _lingkaran_ yang sama. Kosongkan untuk memakai teks bawaan.",
        T::LongText,
    ),
    spec(
        K::HeroCardOnePhoto,
        "home.card1_photo",
        G::Home,
        "Kartu foto 1: gambar",
        "Foto polaroid di samping judul hero. PNG, JPG, atau WebP maksimal 10 MB, otomatis dikonversi ke WebP. Tanpa gambar, kartu menampilkan inisial nama.",
        T::Image,
    ),
    spec(
        K::HeroCardOneName,
        "home.card1_name",
        G::Home,
        "Kartu foto 1: nama",
        "Nama di bawah foto, maksimal 24 karakter. Kosongkan untuk menampilkan tenaga kerja unggulan secara otomatis.",
        T::Text,
    ),
    spec(
        K::HeroCardOneRating,
        "home.card1_rating",
        G::Home,
        "Kartu foto 1: rating bintang",
        "Angka 0 sampai 5 dengan satu desimal, misalnya 4.9. Kosongkan untuk menyembunyikan bintang.",
        T::Rating,
    ),
    spec(
        K::HeroCardTwoPhoto,
        "home.card2_photo",
        G::Home,
        "Kartu foto 2: gambar",
        "Foto polaroid di samping judul hero. PNG, JPG, atau WebP maksimal 10 MB, otomatis dikonversi ke WebP. Tanpa gambar, kartu menampilkan inisial nama.",
        T::Image,
    ),
    spec(
        K::HeroCardTwoName,
        "home.card2_name",
        G::Home,
        "Kartu foto 2: nama",
        "Nama di bawah foto, maksimal 24 karakter. Kosongkan untuk menampilkan tenaga kerja unggulan secara otomatis.",
        T::Text,
    ),
    spec(
        K::HeroCardTwoRating,
        "home.card2_rating",
        G::Home,
        "Kartu foto 2: rating bintang",
        "Angka 0 sampai 5 dengan satu desimal, misalnya 4.9. Kosongkan untuk menyembunyikan bintang.",
        T::Rating,
    ),
    spec(
        K::SeoTitle,
        "seo.title",
        G::Seo,
        "Judul default",
        "Judul halaman beranda dan judul cadangan halaman lain.",
        T::Text,
    ),
    spec(
        K::SeoDescription,
        "seo.description",
        G::Seo,
        "Deskripsi meta",
        "Ringkasan 150–160 karakter untuk hasil pencarian.",
        T::LongText,
    ),
    spec(
        K::SeoKeywords,
        "seo.keywords",
        G::Seo,
        "Kata kunci",
        "Dipisahkan koma.",
        T::Text,
    ),
    spec(
        K::SeoImage,
        "seo.image",
        G::Seo,
        "Gambar berbagi (Open Graph)",
        "Tampil saat tautan dibagikan di media sosial. Ukuran 1200×630 disarankan.",
        T::Image,
    ),
    spec(
        K::SeoIndexable,
        "seo.indexable",
        G::Seo,
        "Izinkan mesin pencari",
        "Matikan untuk situs staging agar tidak diindeks.",
        T::Toggle,
    ),
    spec(
        K::ContactEmail,
        "contact.email",
        G::Contact,
        "Email kontak",
        "Email yang bisa dihubungi pengguna.",
        T::Email,
    ),
    spec(
        K::ContactPhone,
        "contact.phone",
        G::Contact,
        "Telepon",
        "Nomor telepon kantor.",
        T::Phone,
    ),
    spec(
        K::ContactWhatsapp,
        "contact.whatsapp",
        G::Contact,
        "WhatsApp",
        "Nomor WhatsApp, misalnya 6281234567890.",
        T::Phone,
    ),
    spec(
        K::ContactAddress,
        "contact.address",
        G::Contact,
        "Alamat",
        "Alamat kantor.",
        T::LongText,
    ),
    spec(
        K::ContactHours,
        "contact.hours",
        G::Contact,
        "Jam operasional",
        "Misalnya Senin–Jumat 08.00–17.00 WIB.",
        T::Text,
    ),
    spec(
        K::SocialInstagram,
        "social.instagram",
        G::Contact,
        "Instagram",
        "URL profil Instagram.",
        T::Url,
    ),
    spec(
        K::SocialFacebook,
        "social.facebook",
        G::Contact,
        "Facebook",
        "URL halaman Facebook.",
        T::Url,
    ),
    spec(
        K::SocialTiktok,
        "social.tiktok",
        G::Contact,
        "TikTok",
        "URL profil TikTok.",
        T::Url,
    ),
    spec(
        K::PaymentProvider,
        "payment.provider",
        G::Payment,
        "Penyedia",
        "Penyedia payment gateway yang dipakai.",
        T::Choice(PAYMENT_PROVIDERS),
    ),
    spec(
        K::PaymentProduction,
        "payment.production",
        G::Payment,
        "Mode produksi",
        "Matikan untuk memakai lingkungan sandbox.",
        T::Toggle,
    ),
    spec(
        K::PaymentMerchantId,
        "payment.merchant_id",
        G::Payment,
        "Merchant ID",
        "Disiapkan untuk pembayaran kartu.",
        T::Text,
    ),
    spec(
        K::PaymentClientKey,
        "payment.client_key",
        G::Payment,
        "Client key",
        "Disiapkan untuk pembayaran kartu.",
        T::Text,
    ),
    spec(
        K::PaymentServerKey,
        "payment.server_key",
        G::Payment,
        "Server key",
        "Untuk otentikasi API. Disimpan terenkripsi.",
        T::Secret,
    ),
    spec(
        K::PaymentSignatureKey,
        "payment.signature_key",
        G::Payment,
        "Signature secret key",
        "Untuk memverifikasi notifikasi. Bila kosong, server key yang dipakai. Disimpan terenkripsi.",
        T::Secret,
    ),
    spec(
        K::PaymentSanitize,
        "payment.sanitize",
        G::Payment,
        "Rapikan data pelanggan",
        "Potong data pelanggan sesuai batas panjang field gateway.",
        T::Toggle,
    ),
    spec(
        K::PaymentThreeDs,
        "payment.three_ds",
        G::Payment,
        "3D Secure",
        "Disiapkan untuk pembayaran kartu.",
        T::Toggle,
    ),
    spec(
        K::EmailEnabled,
        "email.enabled",
        G::Email,
        "Kirim email notifikasi",
        "Kirim salinan notifikasi penting ke email pengguna.",
        T::Toggle,
    ),
    spec(
        K::EmailApiKey,
        "email.api_key",
        G::Email,
        "Brevo API key",
        "Dibuat di Brevo: SMTP & API, API Keys. Disimpan terenkripsi.",
        T::Secret,
    ),
    spec(
        K::EmailSenderName,
        "email.sender_name",
        G::Email,
        "Nama pengirim",
        "Nama yang tampil sebagai pengirim email.",
        T::Text,
    ),
    spec(
        K::EmailSenderAddress,
        "email.sender_address",
        G::Email,
        "Email pengirim",
        "Harus alamat atau domain yang sudah diverifikasi di Brevo.",
        T::Email,
    ),
    spec(
        K::EmailReplyTo,
        "email.reply_to",
        G::Email,
        "Email balasan",
        "Alamat yang menerima balasan dari pengguna.",
        T::Email,
    ),
    spec(
        K::BusinessFeeBps,
        "business.platform_fee_bps",
        G::Business,
        "Biaya platform (basis poin)",
        "500 berarti 5%. Berlaku untuk kontrak baru.",
        T::Integer { min: 0, max: 3_000 },
    ),
    spec(
        K::BusinessContractSignHours,
        "business.contract_sign_hours",
        G::Business,
        "Batas persetujuan kontrak (jam)",
        "Waktu agency menyetujui kontrak sebelum kedaluwarsa.",
        T::Integer { min: 1, max: 168 },
    ),
    spec(
        K::BusinessPaymentExpiryMinutes,
        "business.payment_expiry_minutes",
        G::Business,
        "Masa berlaku pembayaran (menit)",
        "Masa berlaku Virtual Account dan GoPay.",
        T::Integer {
            min: 15,
            max: 4_320,
        },
    ),
    spec(
        K::BusinessReconcileMinutes,
        "business.reconcile_after_minutes",
        G::Business,
        "Cek ulang pembayaran tertunda (menit)",
        "Pembayaran tertunda lebih lama dari ini dicek ulang ke payment gateway.",
        T::Integer { min: 5, max: 1_440 },
    ),
    spec(
        K::BusinessAutoConfirmHours,
        "business.auto_confirm_hours",
        G::Business,
        "Konfirmasi otomatis (jam)",
        "Order otomatis dikonfirmasi setelah agency menandai selesai.",
        T::Integer { min: 24, max: 336 },
    ),
    spec(
        K::BusinessDisputeWindowHours,
        "business.dispute_window_hours",
        G::Business,
        "Masa sanggah (jam)",
        "Waktu pengajuan dispute setelah order selesai.",
        T::Integer { min: 1, max: 168 },
    ),
];

impl SettingKey {
    pub fn spec(self) -> &'static SettingSpec {
        SPECS
            .iter()
            .find(|spec| spec.key == self)
            .unwrap_or(&SPECS[0])
    }

    pub fn code(self) -> &'static str {
        self.spec().code
    }

    pub fn is_secret(self) -> bool {
        self.spec().kind == SettingKind::Secret
    }
}

pub fn image_keys() -> impl Iterator<Item = &'static str> {
    SPECS
        .iter()
        .filter(|spec| spec.kind == SettingKind::Image)
        .map(|spec| spec.code)
}

pub fn specs_for(group: SettingGroup) -> impl Iterator<Item = &'static SettingSpec> {
    SPECS.iter().filter(move |spec| spec.group == group)
}

pub fn find_spec(code: &str) -> Option<&'static SettingSpec> {
    SPECS.iter().find(|spec| spec.code == code)
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct InvalidSetting(pub String);

pub fn toggle_value(enabled: bool) -> &'static str {
    if enabled { TRUE_VALUE } else { FALSE_VALUE }
}

pub fn parse_toggle(raw: &str) -> Option<bool> {
    match raw {
        TRUE_VALUE => Some(true),
        FALSE_VALUE => Some(false),
        _ => None,
    }
}

pub fn normalize(spec: &SettingSpec, raw: &str) -> Result<String, InvalidSetting> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    match spec.kind {
        SettingKind::Text => limited(spec, value, text_max(spec.key)),
        SettingKind::LongText => limited(spec, value, LONG_TEXT_MAX),
        SettingKind::Secret => limited(spec, value, SECRET_MAX),
        SettingKind::Image => Ok(value.to_owned()),
        SettingKind::Rating => rating(spec, value),
        SettingKind::Url => url(spec, value),
        SettingKind::Email => email(spec, value),
        SettingKind::Phone => phone(spec, value),
        SettingKind::Toggle => parse_toggle(value)
            .map(|enabled| toggle_value(enabled).to_owned())
            .ok_or_else(|| invalid(spec, "harus aktif atau nonaktif")),
        SettingKind::Integer { min, max } => integer(spec, value, min, max),
        SettingKind::Choice(options) => options
            .iter()
            .find(|(code, _)| *code == value)
            .map(|(code, _)| (*code).to_owned())
            .ok_or_else(|| invalid(spec, "pilihan tidak tersedia")),
    }
}

pub fn secret_hint(secret: &str) -> String {
    let tail: String = secret
        .chars()
        .rev()
        .take(SECRET_HINT_CHARS)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("••••{tail}")
}

fn invalid(spec: &SettingSpec, reason: &str) -> InvalidSetting {
    InvalidSetting(format!("{} {reason}", spec.label))
}

fn limited(spec: &SettingSpec, value: &str, max: usize) -> Result<String, InvalidSetting> {
    if char_count(value) > max {
        return Err(invalid(spec, &format!("maksimal {max} karakter")));
    }
    Ok(value.to_owned())
}

fn text_max(key: SettingKey) -> usize {
    match key {
        SettingKey::HeroCardOneName | SettingKey::HeroCardTwoName => CARD_NAME_MAX,
        _ => SHORT_TEXT_MAX,
    }
}

fn rating(spec: &SettingSpec, value: &str) -> Result<String, InvalidSetting> {
    let tenths =
        parse_tenths(value).ok_or_else(|| invalid(spec, "harus angka 0 sampai 5, misalnya 4.9"))?;
    Ok(format!(
        "{}.{}",
        tenths / TENTHS_PER_UNIT,
        tenths % TENTHS_PER_UNIT
    ))
}

fn parse_tenths(value: &str) -> Option<u32> {
    let (whole, fraction) = value.split_once(RATING_SEPARATORS).unwrap_or((value, "0"));
    let all_digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
    if !all_digits(whole) || !all_digits(fraction) || fraction.len() != 1 {
        return None;
    }
    let tenths =
        whole.parse::<u32>().ok()?.checked_mul(TENTHS_PER_UNIT)? + fraction.parse::<u32>().ok()?;
    (tenths <= RATING_MAX_TENTHS).then_some(tenths)
}

fn url(spec: &SettingSpec, value: &str) -> Result<String, InvalidSetting> {
    let valid = URL_SCHEMES.iter().any(|scheme| value.starts_with(scheme))
        && !value.chars().any(char::is_whitespace)
        && value.len() <= URL_MAX;
    if !valid {
        return Err(invalid(spec, "harus URL lengkap yang diawali https://"));
    }
    Ok(value.trim_end_matches('/').to_owned())
}

fn email(spec: &SettingSpec, value: &str) -> Result<String, InvalidSetting> {
    let normalized = value.to_lowercase();
    if !is_valid_email(&normalized) {
        return Err(invalid(spec, "tidak valid"));
    }
    Ok(normalized)
}

fn phone(spec: &SettingSpec, value: &str) -> Result<String, InvalidSetting> {
    let normalized = normalize_phone(value);
    if !is_valid_phone(&normalized) {
        return Err(invalid(spec, "harus 10 sampai 15 digit"));
    }
    Ok(normalized)
}

fn integer(spec: &SettingSpec, value: &str, min: i64, max: i64) -> Result<String, InvalidSetting> {
    let number: i64 = value
        .parse()
        .map_err(|_| invalid(spec, "harus berupa angka bulat"))?;
    if !(min..=max).contains(&number) {
        return Err(invalid(spec, &format!("harus antara {min} dan {max}")));
    }
    Ok(number.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_unique_spec() {
        let mut codes: Vec<&str> = SPECS.iter().map(|spec| spec.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), SPECS.len());
        for spec in &SPECS {
            assert_eq!(spec.key.spec().code, spec.code);
        }
    }

    #[test]
    fn normalizes_by_kind() {
        let url_spec = SettingKey::SiteUrl.spec();
        assert_eq!(
            normalize(url_spec, " https://pembantu.web.id/ "),
            Ok("https://pembantu.web.id".to_owned())
        );
        assert!(normalize(url_spec, "pembantu.web.id").is_err());
        assert_eq!(
            normalize(SettingKey::ContactEmail.spec(), "Halo@Contoh.ID"),
            Ok("halo@contoh.id".to_owned())
        );
        assert_eq!(
            normalize(SettingKey::ContactWhatsapp.spec(), "0812-3456-7890"),
            Ok("081234567890".to_owned())
        );
        assert_eq!(
            normalize(SettingKey::SeoIndexable.spec(), "false"),
            Ok("false".to_owned())
        );
        assert_eq!(
            normalize(SettingKey::SiteName.spec(), "   "),
            Ok(String::new())
        );
    }

    #[test]
    fn enforces_business_bounds() {
        let fee = SettingKey::BusinessFeeBps.spec();
        assert_eq!(normalize(fee, "750"), Ok("750".to_owned()));
        assert!(normalize(fee, "3001").is_err());
        assert!(normalize(fee, "lima").is_err());
        assert!(normalize(SettingKey::BusinessAutoConfirmHours.spec(), "12").is_err());
    }

    #[test]
    fn normalizes_star_ratings() {
        let spec = SettingKey::HeroCardOneRating.spec();
        assert_eq!(normalize(spec, "4,9"), Ok("4.9".to_owned()));
        assert_eq!(normalize(spec, "5"), Ok("5.0".to_owned()));
        assert_eq!(normalize(spec, "0.5"), Ok("0.5".to_owned()));
        for bad in ["5.1", "4.95", "-1", "empat", "4.", ".9", "99999999999"] {
            assert!(normalize(spec, bad).is_err(), "{bad} harus ditolak");
        }
        let name = SettingKey::HeroCardOneName.spec();
        assert!(normalize(name, &"a".repeat(CARD_NAME_MAX + 1)).is_err());
    }

    #[test]
    fn hints_show_only_the_tail() {
        assert_eq!(secret_hint("SB-Mid-server-abcd1234"), "••••1234");
        assert_eq!(secret_hint("ab"), "••••ab");
    }

    #[test]
    fn groups_round_trip_codes() {
        for group in SettingGroup::ALL {
            assert_eq!(SettingGroup::from_code(group.code()), Some(group));
            assert!(specs_for(group).count() > 0);
        }
    }
}
