use crate::validation::{FieldErrors, char_count};

pub const TITLE_MIN: usize = 2;
pub const TITLE_MAX: usize = 120;
pub const SLUG_MAX: usize = 80;
pub const META_DESCRIPTION_MAX: usize = 160;
pub const BODY_MAX: usize = 50_000;
pub const QUESTION_MIN: usize = 5;
pub const QUESTION_MAX: usize = 200;
pub const ANSWER_MAX: usize = 5_000;
pub const AUTHOR_MIN: usize = 2;
pub const AUTHOR_MAX: usize = 80;
pub const AUTHOR_DETAIL_MAX: usize = 80;
pub const QUOTE_MIN: usize = 10;
pub const QUOTE_MAX: usize = 600;
pub const RATING_MIN: i16 = 1;
pub const RATING_MAX: i16 = 5;
pub const SORT_ORDER_MAX: i32 = 9_999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemPage {
    About,
    Terms,
    Privacy,
    Refund,
    Contact,
    Faq,
}

impl SystemPage {
    pub const ALL: [SystemPage; 6] = [
        SystemPage::About,
        SystemPage::Terms,
        SystemPage::Privacy,
        SystemPage::Refund,
        SystemPage::Contact,
        SystemPage::Faq,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            SystemPage::About => "about-us",
            SystemPage::Terms => "terms-and-conditions",
            SystemPage::Privacy => "privacy-policy",
            SystemPage::Refund => "cancellation-refund-policy",
            SystemPage::Contact => "contact",
            SystemPage::Faq => "faq",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            SystemPage::About => "Tentang Kami",
            SystemPage::Terms => "Syarat & Ketentuan",
            SystemPage::Privacy => "Kebijakan Privasi",
            SystemPage::Refund => "Kebijakan Pembatalan & Refund",
            SystemPage::Contact => "Kontak",
            SystemPage::Faq => "FAQ",
        }
    }

    pub fn path(self) -> String {
        format!("/{}", self.slug())
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.slug() == slug)
    }
}

pub const CUSTOM_PAGE_PREFIX: &str = "/pages/";

pub fn page_path(slug: &str) -> String {
    match SystemPage::from_slug(slug) {
        Some(page) => page.path(),
        None => format!("{CUSTOM_PAGE_PREFIX}{slug}"),
    }
}

pub fn slugify(value: &str) -> String {
    let mut slug = String::with_capacity(value.len());
    for character in value.trim().to_lowercase().chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-')
        .chars()
        .take(SLUG_MAX)
        .collect::<String>()
        .trim_end_matches('-')
        .to_owned()
}

pub fn is_valid_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= SLUG_MAX
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !slug.contains("--")
        && slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

#[derive(Debug, Clone, Default)]
pub struct PageInput {
    pub title: String,
    pub slug: String,
    pub meta_description: String,
    pub body_markdown: String,
    pub is_published: bool,
    pub show_in_footer: bool,
    pub sort_order: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageDraft {
    pub title: String,
    pub slug: String,
    pub meta_description: Option<String>,
    pub body_markdown: String,
    pub is_published: bool,
    pub show_in_footer: bool,
    pub sort_order: i32,
}

impl PageInput {
    pub fn validate(&self) -> Result<PageDraft, FieldErrors> {
        self.validate_for(None)
    }

    pub fn validate_for(&self, system: Option<SystemPage>) -> Result<PageDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let title = self.title.trim().to_owned();
        if !(TITLE_MIN..=TITLE_MAX).contains(&char_count(&title)) {
            errors.add(
                "title",
                format!("Judul {TITLE_MIN} sampai {TITLE_MAX} karakter"),
            );
        }
        let slug = match system {
            Some(page) => page.slug().to_owned(),
            None => self.custom_slug(&title, &mut errors),
        };
        let meta_description = optional(&self.meta_description);
        if meta_description
            .as_deref()
            .is_some_and(|text| char_count(text) > META_DESCRIPTION_MAX)
        {
            errors.add(
                "meta_description",
                format!("Deskripsi meta maksimal {META_DESCRIPTION_MAX} karakter"),
            );
        }
        let body_markdown = self.body_markdown.trim().to_owned();
        if char_count(&body_markdown) > BODY_MAX {
            errors.add(
                "body_markdown",
                format!("Isi halaman maksimal {BODY_MAX} karakter"),
            );
        }
        let sort_order = parse_sort_order(&self.sort_order, &mut errors);
        errors.into_result(PageDraft {
            title,
            slug,
            meta_description,
            body_markdown,
            is_published: self.is_published,
            show_in_footer: self.show_in_footer,
            sort_order,
        })
    }
}

impl PageInput {
    fn custom_slug(&self, title: &str, errors: &mut FieldErrors) -> String {
        let raw_slug = self.slug.trim();
        let slug = if raw_slug.is_empty() {
            slugify(title)
        } else {
            raw_slug.to_owned()
        };
        if !is_valid_slug(&slug) {
            errors.add("slug", "Slug hanya huruf kecil, angka, dan tanda hubung");
        } else if SystemPage::from_slug(&slug).is_some() {
            errors.add("slug", "Slug ini dipakai halaman wajib");
        }
        slug
    }
}

#[derive(Debug, Clone, Default)]
pub struct FaqInput {
    pub question: String,
    pub answer_markdown: String,
    pub is_published: bool,
    pub sort_order: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaqDraft {
    pub question: String,
    pub answer_markdown: String,
    pub is_published: bool,
    pub sort_order: i32,
}

impl FaqInput {
    pub fn validate(&self) -> Result<FaqDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let question = self.question.trim().to_owned();
        if !(QUESTION_MIN..=QUESTION_MAX).contains(&char_count(&question)) {
            errors.add(
                "question",
                format!("Pertanyaan {QUESTION_MIN} sampai {QUESTION_MAX} karakter"),
            );
        }
        let answer_markdown = self.answer_markdown.trim().to_owned();
        if answer_markdown.is_empty() || char_count(&answer_markdown) > ANSWER_MAX {
            errors.add(
                "answer_markdown",
                format!("Jawaban wajib diisi, maksimal {ANSWER_MAX} karakter"),
            );
        }
        let sort_order = parse_sort_order(&self.sort_order, &mut errors);
        errors.into_result(FaqDraft {
            question,
            answer_markdown,
            is_published: self.is_published,
            sort_order,
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct TestimonialInput {
    pub author_name: String,
    pub author_role: String,
    pub city: String,
    pub rating: String,
    pub quote: String,
    pub is_featured: bool,
    pub is_published: bool,
    pub sort_order: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestimonialDraft {
    pub author_name: String,
    pub author_role: Option<String>,
    pub city: Option<String>,
    pub rating: i16,
    pub quote: String,
    pub is_featured: bool,
    pub is_published: bool,
    pub sort_order: i32,
}

impl TestimonialInput {
    pub fn validate(&self) -> Result<TestimonialDraft, FieldErrors> {
        let mut errors = FieldErrors::new();
        let author_name = self.author_name.trim().to_owned();
        if !(AUTHOR_MIN..=AUTHOR_MAX).contains(&char_count(&author_name)) {
            errors.add(
                "author_name",
                format!("Nama {AUTHOR_MIN} sampai {AUTHOR_MAX} karakter"),
            );
        }
        let author_role = optional(&self.author_role);
        if author_role
            .as_deref()
            .is_some_and(|text| char_count(text) > AUTHOR_DETAIL_MAX)
        {
            errors.add(
                "author_role",
                format!("Peran maksimal {AUTHOR_DETAIL_MAX} karakter"),
            );
        }
        let city = optional(&self.city);
        if city
            .as_deref()
            .is_some_and(|text| char_count(text) > AUTHOR_DETAIL_MAX)
        {
            errors.add(
                "city",
                format!("Kota maksimal {AUTHOR_DETAIL_MAX} karakter"),
            );
        }
        let rating = self
            .rating
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|value| (RATING_MIN..=RATING_MAX).contains(value));
        if rating.is_none() {
            errors.add(
                "rating",
                format!("Pilih bintang {RATING_MIN} sampai {RATING_MAX}"),
            );
        }
        let quote = self.quote.trim().to_owned();
        if !(QUOTE_MIN..=QUOTE_MAX).contains(&char_count(&quote)) {
            errors.add(
                "quote",
                format!("Testimoni {QUOTE_MIN} sampai {QUOTE_MAX} karakter"),
            );
        }
        let sort_order = parse_sort_order(&self.sort_order, &mut errors);
        errors.into_result(TestimonialDraft {
            author_name,
            author_role,
            city,
            rating: rating.unwrap_or(RATING_MAX),
            quote,
            is_featured: self.is_featured,
            is_published: self.is_published,
            sort_order,
        })
    }
}

pub fn stars(rating: i16) -> (usize, usize) {
    let filled = usize::try_from(rating.clamp(RATING_MIN, RATING_MAX)).unwrap_or_default();
    let total = usize::try_from(RATING_MAX).unwrap_or_default();
    (filled, total - filled)
}

fn optional(value: &str) -> Option<String> {
    Some(value.trim().to_owned()).filter(|text| !text.is_empty())
}

fn parse_sort_order(raw: &str, errors: &mut FieldErrors) -> i32 {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0;
    }
    match trimmed.parse::<i32>() {
        Ok(value) if (0..=SORT_ORDER_MAX).contains(&value) => value,
        _ => {
            errors.add(
                "sort_order",
                format!("Urutan berupa angka 0 sampai {SORT_ORDER_MAX}"),
            );
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugifies_titles() {
        assert_eq!(slugify("  Cara Kerja Escrow! "), "cara-kerja-escrow");
        assert_eq!(slugify("Syarat & Ketentuan"), "syarat-ketentuan");
        assert!(is_valid_slug("panduan-agency-2026"));
        assert!(!is_valid_slug("Panduan"));
        assert!(!is_valid_slug("a--b"));
    }

    #[test]
    fn pages_reject_system_slugs_and_bad_titles() {
        let input = PageInput {
            title: "Privacy Policy".to_owned(),
            ..PageInput::default()
        };
        assert!(input.validate().is_err());
        assert_eq!(
            input
                .validate_for(Some(SystemPage::Privacy))
                .map(|draft| draft.slug),
            Ok("privacy-policy".to_owned())
        );
        let ok = PageInput {
            title: "Panduan Agency".to_owned(),
            body_markdown: "# Halo".to_owned(),
            is_published: true,
            ..PageInput::default()
        };
        let draft = ok.validate().map_err(|_| "invalid");
        assert_eq!(
            draft.map(|draft| draft.slug),
            Ok("panduan-agency".to_owned())
        );
    }

    #[test]
    fn testimonials_need_valid_rating() {
        let mut input = TestimonialInput {
            author_name: "Bu Rahma".to_owned(),
            rating: "6".to_owned(),
            quote: "Sangat membantu keluarga kami.".to_owned(),
            ..TestimonialInput::default()
        };
        assert!(input.validate().is_err());
        input.rating = "5".to_owned();
        assert_eq!(input.validate().map(|draft| draft.rating), Ok(5));
        assert_eq!(stars(4), (4, 1));
    }

    #[test]
    fn system_paths_are_top_level() {
        assert_eq!(page_path("faq"), "/faq");
        assert_eq!(page_path("panduan-agency"), "/pages/panduan-agency");
    }
}
