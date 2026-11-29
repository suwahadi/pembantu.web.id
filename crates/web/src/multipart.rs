use std::collections::HashMap;

use axum::extract::Multipart;
use axum::extract::multipart::MultipartError;

#[derive(Debug, Default)]
pub struct MultipartForm {
    values: HashMap<String, Vec<String>>,
    files: HashMap<String, Vec<Vec<u8>>>,
}

impl MultipartForm {
    pub async fn read(mut multipart: Multipart) -> Result<Self, MultipartError> {
        let mut form = Self::default();
        while let Some(field) = multipart.next_field().await? {
            let Some(name) = field.name().map(str::to_owned) else {
                continue;
            };
            if field.file_name().is_some() {
                let bytes = field.bytes().await?;
                if !bytes.is_empty() {
                    form.files.entry(name).or_default().push(bytes.to_vec());
                }
            } else {
                let text = field.text().await?;
                form.values.entry(name).or_default().push(text);
            }
        }
        Ok(form)
    }

    pub fn text(&self, name: &str) -> String {
        self.values
            .get(name)
            .and_then(|values| values.first())
            .cloned()
            .unwrap_or_default()
    }

    pub fn all(&self, name: &str) -> Vec<String> {
        self.values.get(name).cloned().unwrap_or_default()
    }

    pub fn checked(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub fn file(&self, name: &str) -> Option<&[u8]> {
        self.files
            .get(name)
            .and_then(|files| files.first())
            .map(Vec::as_slice)
    }

    pub fn files_named(&self, name: &str) -> Vec<&[u8]> {
        self.files
            .get(name)
            .map(|files| files.iter().map(Vec::as_slice).collect())
            .unwrap_or_default()
    }

    pub fn column(&self, name: &str, row: usize) -> String {
        self.values
            .get(name)
            .and_then(|values| values.get(row))
            .cloned()
            .unwrap_or_default()
    }

    pub fn row_count(&self, names: &[&str]) -> usize {
        names
            .iter()
            .map(|name| self.values.get(*name).map_or(0, Vec::len))
            .max()
            .unwrap_or(0)
    }
}
