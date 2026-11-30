use std::fmt::Write;

use axum::extract::State;
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use db::content::{self, Visibility};

use crate::error::AppResult;
use crate::settings::SiteInfo;
use crate::state::AppState;

const PRIVATE_PREFIXES: [&str; 12] = [
    "/admin",
    "/agency",
    "/pesanan",
    "/pembayaran",
    "/checkout",
    "/notifikasi",
    "/profil",
    "/rekening-bank",
    "/wallet-ledger",
    "/media/private",
    "/onboarding",
    "/api",
];
const STATIC_PATHS: [&str; 3] = ["/", "/cari", "/testimonials"];
const XML_TYPE: &str = "application/xml; charset=utf-8";
const TEXT_TYPE: &str = "text/plain; charset=utf-8";

struct Entry {
    path: String,
    updated_at: Option<DateTime<Utc>>,
}

pub async fn robots(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let site = state.site();
    let body = if site.seo.indexable {
        allow_rules(&base_url(&state, &site, &headers))
    } else {
        "User-agent: *\nDisallow: /\n".to_owned()
    };
    ([(header::CONTENT_TYPE, TEXT_TYPE)], body).into_response()
}

pub async fn sitemap(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Response> {
    let site = state.site();
    let base = base_url(&state, &site, &headers);
    let mut entries: Vec<Entry> = STATIC_PATHS
        .iter()
        .map(|path| Entry {
            path: (*path).to_owned(),
            updated_at: None,
        })
        .collect();
    let pages = content::list_pages(&state.pool).await?;
    entries.extend(
        pages
            .into_iter()
            .filter(|page| page.is_published)
            .map(|page| Entry {
                path: page.path(),
                updated_at: Some(page.updated_at),
            }),
    );
    if content::list_testimonials(&state.pool, Visibility::PublishedOnly, false, Some(1))
        .await?
        .is_empty()
    {
        entries.retain(|entry| entry.path != "/testimonials");
    }
    let workers = db::catalog::sitemap_workers(&state.pool).await?;
    entries.extend(workers.into_iter().map(|worker| Entry {
        path: format!("/worker/{}", worker.public_id),
        updated_at: Some(worker.updated_at),
    }));
    Ok((
        [(header::CONTENT_TYPE, XML_TYPE)],
        render_sitemap(&base, &entries),
    )
        .into_response())
}

fn allow_rules(base: &str) -> String {
    let mut body = String::from("User-agent: *\nAllow: /\n");
    for prefix in PRIVATE_PREFIXES {
        let _ = writeln!(body, "Disallow: {prefix}");
    }
    let _ = write!(body, "\nSitemap: {base}/sitemap.xml\n");
    body
}

fn render_sitemap(base: &str, entries: &[Entry]) -> String {
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
    );
    for entry in entries {
        let _ = write!(
            xml,
            "  <url><loc>{}</loc>",
            escape(&format!("{base}{}", entry.path))
        );
        if let Some(updated_at) = entry.updated_at {
            let _ = write!(xml, "<lastmod>{}</lastmod>", updated_at.format("%Y-%m-%d"));
        }
        xml.push_str("</url>\n");
    }
    xml.push_str("</urlset>\n");
    xml
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(crate) fn base_url(state: &AppState, site: &SiteInfo, headers: &HeaderMap) -> String {
    if let Some(url) = &site.url {
        return url.trim_end_matches('/').to_owned();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("localhost");
    let scheme = if state.config.is_production() {
        "https"
    } else {
        "http"
    };
    format!("{scheme}://{host}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_escaped_sitemap_entries() {
        let entries = [
            Entry {
                path: "/".to_owned(),
                updated_at: None,
            },
            Entry {
                path: "/pages/a&b".to_owned(),
                updated_at: DateTime::from_timestamp(1_764_374_400, 0),
            },
        ];
        let xml = render_sitemap("https://pembantu.web.id", &entries);
        assert!(xml.contains("<loc>https://pembantu.web.id/</loc>"));
        assert!(xml.contains(
            "<loc>https://pembantu.web.id/pages/a&amp;b</loc><lastmod>2025-11-29</lastmod>"
        ));
    }

    #[test]
    fn robots_blocks_private_areas_and_points_to_sitemap() {
        let body = allow_rules("https://pembantu.web.id");
        assert!(body.contains("Disallow: /admin\n"));
        assert!(body.contains("Disallow: /media/private\n"));
        assert!(body.ends_with("Sitemap: https://pembantu.web.id/sitemap.xml\n"));
    }
}
