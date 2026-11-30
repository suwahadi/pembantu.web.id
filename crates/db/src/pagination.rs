pub const ADMIN_PAGE_SIZE: i64 = 50;
pub const EXPORT_LIMIT: i64 = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    page: i64,
    size: i64,
}

impl PageRequest {
    pub fn new(page: i64) -> Self {
        Self {
            page: page.max(1),
            size: ADMIN_PAGE_SIZE,
        }
    }

    pub fn export() -> Self {
        Self {
            page: 1,
            size: EXPORT_LIMIT,
        }
    }

    pub fn page(self) -> i64 {
        self.page
    }

    pub fn limit(self) -> i64 {
        self.size
    }

    pub fn offset(self) -> i64 {
        (self.page - 1).saturating_mul(self.size)
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self::new(1)
    }
}

#[derive(Debug, Clone)]
pub struct Paged<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
}

impl<T> Paged<T> {
    pub fn new(items: Vec<T>, total: i64, request: PageRequest) -> Self {
        Self {
            items,
            total,
            page: request.page(),
        }
    }

    pub fn total_pages(&self) -> i64 {
        ((self.total + ADMIN_PAGE_SIZE - 1) / ADMIN_PAGE_SIZE).max(1)
    }

    pub fn has_previous(&self) -> bool {
        self.page > 1
    }

    pub fn has_next(&self) -> bool {
        self.page < self.total_pages()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_offsets_and_page_bounds() {
        assert_eq!(PageRequest::new(0).offset(), 0);
        assert_eq!(PageRequest::new(3).offset(), 2 * ADMIN_PAGE_SIZE);
        let paged = Paged::new(vec![1, 2], ADMIN_PAGE_SIZE * 2 + 1, PageRequest::new(2));
        assert_eq!(paged.total_pages(), 3);
        assert!(paged.has_previous() && paged.has_next());
        let empty: Paged<i32> = Paged::new(Vec::new(), 0, PageRequest::default());
        assert_eq!(empty.total_pages(), 1);
        assert!(!empty.has_next());
    }
}
