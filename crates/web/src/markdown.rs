use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

const LINK_REL: &str = "noopener noreferrer nofollow";
const HIGHLIGHT_OPEN: &str = "<span class=\"hl\">";
const CIRCLE_OPEN: &str = "<span class=\"circled\">";
const SPAN_CLOSE: &str = "</span>";
const LINE_BREAK: &str = "<br>";

pub fn render(markdown: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    let parser = Parser::new_ext(markdown, options);
    let mut unsafe_html = String::with_capacity(markdown.len() * 2);
    html::push_html(&mut unsafe_html, parser);
    ammonia::Builder::default()
        .link_rel(Some(LINK_REL))
        .clean(&unsafe_html)
        .to_string()
}

pub fn hero_inline(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len() * 2);
    let mut pending_break = false;
    for event in Parser::new(markdown.trim()) {
        match event {
            Event::Start(Tag::Paragraph | Tag::Heading { .. }) if pending_break => {
                out.push_str(LINE_BREAK);
                pending_break = false;
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_)) => pending_break = true,
            Event::Start(Tag::Strong) => out.push_str(HIGHLIGHT_OPEN),
            Event::Start(Tag::Emphasis) => out.push_str(CIRCLE_OPEN),
            Event::End(TagEnd::Strong | TagEnd::Emphasis) => out.push_str(SPAN_CLOSE),
            Event::Text(text) | Event::Code(text) | Event::Html(text) | Event::InlineHtml(text) => {
                out.push_str(&escape(&text));
            }
            Event::SoftBreak => out.push(' '),
            Event::HardBreak => out.push_str(LINE_BREAK),
            _ => {}
        }
    }
    out
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hero_markdown_maps_to_highlight_and_circle() {
        let html = hero_inline("Cari bantuan yang **bisa dipercaya**, bayar yang _aman_.");
        assert_eq!(
            html,
            "Cari bantuan yang <span class=\"hl\">bisa dipercaya</span>, bayar yang <span class=\"circled\">aman</span>."
        );
    }

    #[test]
    fn hero_markdown_escapes_html_and_drops_other_markup() {
        let html = hero_inline(
            "# Judul <script>alert(1)</script> [tautan](https://contoh.id)\n\nBaris dua",
        );
        assert!(!html.contains("<script"));
        assert!(!html.contains("<a"));
        assert!(!html.contains("<h1"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("tautan"));
        assert!(html.contains("<br>Baris dua"));
    }

    #[test]
    fn renders_common_markdown() {
        let html = render("## Judul\n\n- satu\n- **dua**\n\n[tautan](https://contoh.id)");
        assert!(html.contains("<h2>Judul</h2>"));
        assert!(html.contains("<strong>dua</strong>"));
        assert!(html.contains("rel=\"noopener noreferrer nofollow\""));
    }

    #[test]
    fn strips_scripts_and_handlers() {
        let html = render(
            "<script>alert(1)</script><img src=x onerror=alert(1)>\n\n[x](javascript:alert(1))",
        );
        assert!(!html.contains("<script"));
        assert!(!html.contains("onerror"));
        assert!(!html.contains("javascript:"));
    }
}
