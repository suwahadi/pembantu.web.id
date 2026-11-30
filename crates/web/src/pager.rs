use db::pagination::{PageRequest, Paged};

const PAGE_PARAM: &str = "page";

#[derive(Debug, Clone)]
pub struct Pager {
    pub page: i64,
    pub total_pages: i64,
    pub total: i64,
    pub previous: Option<String>,
    pub next: Option<String>,
}

impl Pager {
    pub fn new<T>(paged: &Paged<T>, path: &str, params: &[(&str, &str)]) -> Self {
        let link = |page: i64| page_url(path, params, page);
        Self {
            page: paged.page,
            total_pages: paged.total_pages(),
            total: paged.total,
            previous: paged.has_previous().then(|| link(paged.page - 1)),
            next: paged.has_next().then(|| link(paged.page + 1)),
        }
    }

    pub fn is_multi_page(&self) -> bool {
        self.total_pages > 1
    }
}

pub fn page_request(raw: &str) -> PageRequest {
    PageRequest::new(raw.trim().parse().unwrap_or(1))
}

pub fn page_url(path: &str, params: &[(&str, &str)], page: i64) -> String {
    let mut parts: Vec<String> = params
        .iter()
        .map(|(key, value)| (key, value.trim()))
        .filter(|(_, value)| !value.is_empty())
        .map(|(key, value)| format!("{key}={}", encode(value)))
        .collect();
    if page > 1 {
        parts.push(format!("{PAGE_PARAM}={page}"));
    }
    if parts.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{}", parts.join("&"))
    }
}

pub fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_keep_filters_and_skip_first_page_number() {
        let paged = Paged::new(vec![0; 50], 120, PageRequest::new(2));
        let pager = Pager::new(
            &paged,
            "/admin/orders",
            &[("status", "paid_escrow"), ("q", "ibu sari"), ("x", " ")],
        );
        assert_eq!(
            pager.previous.as_deref(),
            Some("/admin/orders?status=paid_escrow&q=ibu%20sari")
        );
        assert_eq!(
            pager.next.as_deref(),
            Some("/admin/orders?status=paid_escrow&q=ibu%20sari&page=3")
        );
        assert_eq!(pager.total_pages, 3);
        assert_eq!(page_request("abc").page(), 1);
        assert_eq!(page_request("-4").page(), 1);
    }
}
