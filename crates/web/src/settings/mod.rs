pub mod cipher;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use db::PgPool;
use db::content::FooterLink;
use db::settings::StoredSetting;
use domain::settings::{SPECS, SettingKey, parse_toggle};
use midtrans::{MidtransClient, MidtransConfig, MidtransError};

use self::cipher::{CipherError, SecretCipher};
use crate::config::{AppConfig, BusinessRules};
use crate::views::APP_NAME;

const DEFAULT_SLOGAN: &str = "Bantuan rumah tangga tepercaya dengan pembayaran escrow";
const DEFAULT_DESCRIPTION: &str = "Temukan ART, babysitter, perawat lansia, sopir, dan tukang kebun dari agency terverifikasi. Pembayaran ditahan escrow sampai pekerjaan selesai.";
const DEFAULT_HERO_TITLE: &str =
    "Catatan untuk keluarga: cari bantuan yang **bisa dipercaya**, bayar yang _aman_.";
const DEFAULT_HERO_SUBTITLE: &str = "Semua agency sudah dicek admin. Uangnya ditahan dulu (escrow) dan baru diteruskan setelah pekerjaan beres. Kalau ada masalah, tinggal ajukan sanggahan.";
const DEFAULT_FOOTER_NOTE: &str = "marketplace jasa rumah tangga · pembayaran aman lewat escrow";
const DEFAULT_PROVIDER: &str = "midtrans";

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error(transparent)]
    Db(#[from] db::DbError),
    #[error(transparent)]
    Cipher(#[from] CipherError),
    #[error(transparent)]
    Gateway(#[from] MidtransError),
    #[error("SETTINGS_ENCRYPTION_KEY belum diatur di server, kunci rahasia tidak bisa disimpan")]
    CipherMissing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueSource {
    Database,
    Fallback,
    Empty,
}

#[derive(Debug, Clone)]
pub struct ResolvedValue {
    pub value: String,
    pub source: ValueSource,
    pub unreadable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SeoInfo {
    pub title: String,
    pub description: String,
    pub keywords: String,
    pub image: Option<String>,
    pub indexable: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ContactInfo {
    pub email: Option<String>,
    pub phone: Option<String>,
    pub whatsapp: Option<String>,
    pub address: Option<String>,
    pub hours: Option<String>,
    pub instagram: Option<String>,
    pub facebook: Option<String>,
    pub tiktok: Option<String>,
}

impl ContactInfo {
    pub fn whatsapp_link(&self) -> Option<String> {
        self.whatsapp.as_deref().map(|number| {
            let digits: String = number.chars().filter(char::is_ascii_digit).collect();
            let international = match digits.strip_prefix('0') {
                Some(rest) => format!("62{rest}"),
                None => digits,
            };
            format!("https://wa.me/{international}")
        })
    }

    pub fn has_social(&self) -> bool {
        self.instagram.is_some() || self.facebook.is_some() || self.tiktok.is_some()
    }
}

pub const HERO_CARD_SLOTS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeroCard {
    pub photo: Option<String>,
    pub name: String,
    pub rating: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SiteInfo {
    pub name: String,
    pub slogan: String,
    pub url: Option<String>,
    pub logo: Option<String>,
    pub favicon: Option<String>,
    pub footer_note: String,
    pub hero_title_html: String,
    pub hero_subtitle_html: String,
    pub hero_cards: [Option<HeroCard>; HERO_CARD_SLOTS],
    pub seo: SeoInfo,
    pub contact: ContactInfo,
    pub footer_links: Vec<FooterLink>,
}

impl SiteInfo {
    pub fn absolute_url(&self, path: &str) -> String {
        match &self.url {
            Some(base) => format!("{base}{path}"),
            None => path.to_owned(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct EmailSettings {
    pub enabled: bool,
    pub api_key: Option<String>,
    pub sender_name: String,
    pub sender_address: Option<String>,
    pub reply_to: Option<String>,
    pub api_url_override: Option<String>,
}

impl EmailSettings {
    pub fn is_configured(&self) -> bool {
        self.api_key.is_some() && self.sender_address.is_some()
    }

    pub fn is_active(&self) -> bool {
        self.enabled && self.is_configured()
    }
}

#[derive(Debug, Clone)]
pub struct Effective {
    pub site: Arc<SiteInfo>,
    pub business: BusinessRules,
    pub midtrans: Arc<MidtransClient>,
    pub email: Arc<EmailSettings>,
    pub values: Arc<HashMap<&'static str, ResolvedValue>>,
}

#[derive(Debug)]
pub struct SettingsHub {
    base: Arc<AppConfig>,
    cipher: Option<SecretCipher>,
    current: RwLock<Arc<Effective>>,
}

impl SettingsHub {
    pub fn new(base: Arc<AppConfig>) -> Result<Self, SettingsError> {
        let cipher = base
            .settings_key
            .as_deref()
            .map(SecretCipher::from_base64)
            .transpose()?;
        let initial = build(&base, cipher.as_ref(), &[], Vec::new())?;
        Ok(Self {
            base,
            cipher,
            current: RwLock::new(Arc::new(initial)),
        })
    }

    pub async fn reload(&self, pool: &PgPool) -> Result<(), SettingsError> {
        let stored = db::settings::load_all(pool).await?;
        let footer_links = db::content::footer_links(pool).await?;
        let next = build(&self.base, self.cipher.as_ref(), &stored, footer_links)?;
        let mut guard = match self.current.write() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = Arc::new(next);
        Ok(())
    }

    pub fn current(&self) -> Arc<Effective> {
        let guard = match self.current.read() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        Arc::clone(&guard)
    }

    pub fn seal(&self, key: SettingKey, plain: &str) -> Result<String, SettingsError> {
        let cipher = self.cipher.as_ref().ok_or(SettingsError::CipherMissing)?;
        Ok(cipher.encrypt(key.code(), plain)?)
    }

    pub fn can_store_secrets(&self) -> bool {
        self.cipher.is_some()
    }
}

fn build(
    base: &AppConfig,
    cipher: Option<&SecretCipher>,
    stored: &[StoredSetting],
    footer_links: Vec<FooterLink>,
) -> Result<Effective, SettingsError> {
    let by_key: HashMap<&str, &StoredSetting> =
        stored.iter().map(|row| (row.key.as_str(), row)).collect();
    let values: HashMap<&'static str, ResolvedValue> = SPECS
        .iter()
        .map(|spec| {
            (
                spec.code,
                resolve(spec.key, by_key.get(spec.code).copied(), base, cipher),
            )
        })
        .collect();
    let lookup = Lookup(&values);
    let midtrans = MidtransClient::new(gateway_config(&lookup, base))?;
    Ok(Effective {
        site: Arc::new(site_info(&lookup, footer_links)),
        business: business_rules(&lookup, base),
        midtrans: Arc::new(midtrans),
        email: Arc::new(email_settings(&lookup, base)),
        values: Arc::new(values),
    })
}

fn resolve(
    key: SettingKey,
    stored: Option<&StoredSetting>,
    base: &AppConfig,
    cipher: Option<&SecretCipher>,
) -> ResolvedValue {
    let mut unreadable = false;
    let from_db = stored.and_then(|row| {
        if !row.is_secret {
            return Some(row.value.clone());
        }
        let opened = cipher.and_then(|cipher| cipher.decrypt(key.code(), &row.value).ok());
        unreadable = opened.is_none();
        opened
    });
    if let Some(value) = from_db.filter(|value| !value.is_empty()) {
        return ResolvedValue {
            value,
            source: ValueSource::Database,
            unreadable,
        };
    }
    match fallback(key, base).filter(|value| !value.is_empty()) {
        Some(value) => ResolvedValue {
            value,
            source: ValueSource::Fallback,
            unreadable,
        },
        None => ResolvedValue {
            value: String::new(),
            source: ValueSource::Empty,
            unreadable,
        },
    }
}

fn fallback(key: SettingKey, base: &AppConfig) -> Option<String> {
    let business = base.business;
    let gateway = &base.midtrans;
    let email = &base.email;
    let toggle = |value: bool| Some(domain::settings::toggle_value(value).to_owned());
    match key {
        SettingKey::SiteName | SettingKey::SeoTitle => Some(APP_NAME.to_owned()),
        SettingKey::SiteSlogan => Some(DEFAULT_SLOGAN.to_owned()),
        SettingKey::SeoDescription => Some(DEFAULT_DESCRIPTION.to_owned()),
        SettingKey::FooterNote => Some(DEFAULT_FOOTER_NOTE.to_owned()),
        SettingKey::HeroTitle => Some(DEFAULT_HERO_TITLE.to_owned()),
        SettingKey::HeroSubtitle => Some(DEFAULT_HERO_SUBTITLE.to_owned()),
        SettingKey::SeoIndexable => toggle(true),
        SettingKey::PaymentProvider => Some(DEFAULT_PROVIDER.to_owned()),
        SettingKey::PaymentProduction => toggle(gateway.is_production),
        SettingKey::PaymentMerchantId => gateway.merchant_id.clone(),
        SettingKey::PaymentClientKey => gateway.client_key.clone(),
        SettingKey::PaymentServerKey => Some(gateway.server_key.clone()),
        SettingKey::PaymentSignatureKey => gateway.signature_secret_key.clone(),
        SettingKey::PaymentSanitize => toggle(gateway.sanitize),
        SettingKey::PaymentThreeDs => toggle(gateway.three_ds),
        SettingKey::EmailEnabled => toggle(email.enabled),
        SettingKey::EmailApiKey => email.api_key.clone(),
        SettingKey::EmailSenderName => email.sender_name.clone(),
        SettingKey::EmailSenderAddress => email.sender_address.clone(),
        SettingKey::EmailReplyTo => email.reply_to.clone(),
        SettingKey::BusinessFeeBps => Some(business.platform_fee_bps.to_string()),
        SettingKey::BusinessContractSignHours => Some(business.contract_sign_hours.to_string()),
        SettingKey::BusinessPaymentExpiryMinutes => {
            Some(business.payment_expiry_minutes.to_string())
        }
        SettingKey::BusinessReconcileMinutes => Some(business.reconcile_after_minutes.to_string()),
        SettingKey::BusinessAutoConfirmHours => Some(business.auto_confirm_hours.to_string()),
        SettingKey::BusinessDisputeWindowHours => Some(business.dispute_window_hours.to_string()),
        _ => None,
    }
}

struct Lookup<'a>(&'a HashMap<&'static str, ResolvedValue>);

impl Lookup<'_> {
    fn text(&self, key: SettingKey) -> Option<String> {
        self.0
            .get(key.code())
            .map(|resolved| resolved.value.clone())
            .filter(|value| !value.is_empty())
    }

    fn text_or_empty(&self, key: SettingKey) -> String {
        self.text(key).unwrap_or_default()
    }

    fn toggle(&self, key: SettingKey) -> bool {
        self.text(key)
            .and_then(|value| parse_toggle(&value))
            .unwrap_or(false)
    }

    fn hero_card(
        &self,
        photo: SettingKey,
        name: SettingKey,
        rating: SettingKey,
    ) -> Option<HeroCard> {
        self.text(name).map(|name| HeroCard {
            photo: self.text(photo),
            name,
            rating: self.text(rating),
        })
    }

    fn number<T: std::str::FromStr>(&self, key: SettingKey, default: T) -> T {
        self.text(key)
            .and_then(|value| value.parse::<T>().ok())
            .unwrap_or(default)
    }
}

pub fn hero_title_html(markdown: Option<&str>) -> String {
    hero_html(markdown, DEFAULT_HERO_TITLE)
}

pub fn hero_subtitle_html(markdown: Option<&str>) -> String {
    hero_html(markdown, DEFAULT_HERO_SUBTITLE)
}

fn hero_html(markdown: Option<&str>, default: &str) -> String {
    let source = markdown
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default);
    crate::markdown::hero_inline(source)
}

fn site_info(lookup: &Lookup<'_>, footer_links: Vec<FooterLink>) -> SiteInfo {
    SiteInfo {
        name: lookup
            .text(SettingKey::SiteName)
            .unwrap_or_else(|| APP_NAME.to_owned()),
        slogan: lookup.text_or_empty(SettingKey::SiteSlogan),
        url: lookup.text(SettingKey::SiteUrl),
        logo: lookup.text(SettingKey::SiteLogo),
        favicon: lookup.text(SettingKey::SiteFavicon),
        footer_note: lookup.text_or_empty(SettingKey::FooterNote),
        hero_title_html: hero_title_html(lookup.text(SettingKey::HeroTitle).as_deref()),
        hero_subtitle_html: hero_subtitle_html(lookup.text(SettingKey::HeroSubtitle).as_deref()),
        hero_cards: [
            lookup.hero_card(
                SettingKey::HeroCardOnePhoto,
                SettingKey::HeroCardOneName,
                SettingKey::HeroCardOneRating,
            ),
            lookup.hero_card(
                SettingKey::HeroCardTwoPhoto,
                SettingKey::HeroCardTwoName,
                SettingKey::HeroCardTwoRating,
            ),
        ],
        seo: SeoInfo {
            title: lookup.text_or_empty(SettingKey::SeoTitle),
            description: lookup.text_or_empty(SettingKey::SeoDescription),
            keywords: lookup.text_or_empty(SettingKey::SeoKeywords),
            image: lookup.text(SettingKey::SeoImage),
            indexable: lookup.toggle(SettingKey::SeoIndexable),
        },
        contact: ContactInfo {
            email: lookup.text(SettingKey::ContactEmail),
            phone: lookup.text(SettingKey::ContactPhone),
            whatsapp: lookup.text(SettingKey::ContactWhatsapp),
            address: lookup.text(SettingKey::ContactAddress),
            hours: lookup.text(SettingKey::ContactHours),
            instagram: lookup.text(SettingKey::SocialInstagram),
            facebook: lookup.text(SettingKey::SocialFacebook),
            tiktok: lookup.text(SettingKey::SocialTiktok),
        },
        footer_links,
    }
}

fn business_rules(lookup: &Lookup<'_>, base: &AppConfig) -> BusinessRules {
    let fallback = base.business;
    BusinessRules {
        platform_fee_bps: lookup.number(SettingKey::BusinessFeeBps, fallback.platform_fee_bps),
        contract_sign_hours: lookup.number(
            SettingKey::BusinessContractSignHours,
            fallback.contract_sign_hours,
        ),
        payment_expiry_minutes: lookup.number(
            SettingKey::BusinessPaymentExpiryMinutes,
            fallback.payment_expiry_minutes,
        ),
        reconcile_after_minutes: lookup.number(
            SettingKey::BusinessReconcileMinutes,
            fallback.reconcile_after_minutes,
        ),
        job_interval: fallback.job_interval,
        auto_confirm_hours: lookup.number(
            SettingKey::BusinessAutoConfirmHours,
            fallback.auto_confirm_hours,
        ),
        dispute_window_hours: lookup.number(
            SettingKey::BusinessDisputeWindowHours,
            fallback.dispute_window_hours,
        ),
    }
}

fn gateway_config(lookup: &Lookup<'_>, base: &AppConfig) -> MidtransConfig {
    MidtransConfig {
        is_production: lookup.toggle(SettingKey::PaymentProduction),
        merchant_id: lookup.text(SettingKey::PaymentMerchantId),
        client_key: lookup.text(SettingKey::PaymentClientKey),
        server_key: lookup.text_or_empty(SettingKey::PaymentServerKey),
        signature_secret_key: lookup.text(SettingKey::PaymentSignatureKey),
        sanitize: lookup.toggle(SettingKey::PaymentSanitize),
        three_ds: lookup.toggle(SettingKey::PaymentThreeDs),
        api_url_override: base.midtrans.api_url_override.clone(),
    }
}

fn email_settings(lookup: &Lookup<'_>, base: &AppConfig) -> EmailSettings {
    EmailSettings {
        enabled: lookup.toggle(SettingKey::EmailEnabled),
        api_key: lookup.text(SettingKey::EmailApiKey),
        sender_name: lookup
            .text(SettingKey::EmailSenderName)
            .or_else(|| lookup.text(SettingKey::SiteName))
            .unwrap_or_else(|| APP_NAME.to_owned()),
        sender_address: lookup.text(SettingKey::EmailSenderAddress),
        reply_to: lookup.text(SettingKey::EmailReplyTo),
        api_url_override: base.email.api_url_override.clone(),
    }
}
