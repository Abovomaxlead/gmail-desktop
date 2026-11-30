//! Signature text <-> HTML. The native signature editor is a plain multi-line input with a Markdown-ish
//! syntax (the TS app used a contentEditable toolbar editor): `**bold**`, `*italic*`, `__underline__`,
//! `~~strike~~`, `[text](https://link)`, `- ` / `1. ` lists, `> ` quotes and `---` rules. Blank lines
//! separate paragraphs, a single line break becomes `<br>`. [`markdown_to_html`] produces what is saved
//! to Gmail; [`html_to_markdown`] loads an existing (possibly rich) signature back into the editor, and
//! [`preview_document`] renders the HTML with the mail-body renderer.
//!
//! Links go through `gn_core::signature_link::validate_signature_url`: anything that is not http(s)
//! stays plain text, so the editor can never write an active href.

use std::sync::LazyLock;

use gn_core::html::strip_active_markup;
use gn_core::signature_link::validate_signature_url;
use regex::Regex;

use crate::html_render::{Block, Document, Para, parse_html};

/// Gmail rejects send-as signatures beyond ~10,000 characters of HTML.
pub const GMAIL_SIGNATURE_LIMIT: usize = 10_000;

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]\n]+)\]\(([^)\s]+)\)").expect("static regex"));
static BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*\*(\S(?:[^*\n]*?\S)?)\*\*").expect("static regex"));
static UNDERLINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"__(\S(?:[^_\n]*?\S)?)__").expect("static regex"));
static STRIKE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"~~(\S(?:[^~\n]*?\S)?)~~").expect("static regex"));
static ITALIC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*(\S(?:[^*\n]*?\S)?)\*").expect("static regex"));
static ORDERED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+\.\s+(.*)$").expect("static regex"));

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn inline_html(line: &str) -> String {
    let escaped = escape(line);
    // Links are lifted out first so emphasis markers inside a URL are never interpreted.
    let mut links: Vec<String> = Vec::new();
    let with_slots = LINK.replace_all(&escaped, |c: &regex::Captures| match validate_signature_url(&c[2].replace("&amp;", "&")) {
        Some(href) => {
            links.push(format!("<a href=\"{}\">{}</a>", escape(&href), &c[1]));
            format!("\u{1}{}\u{1}", links.len() - 1)
        }
        None => c[0].to_string(),
    });
    let s = BOLD.replace_all(&with_slots, "<b>$1</b>");
    let s = UNDERLINE.replace_all(&s, "<u>$1</u>");
    let s = STRIKE.replace_all(&s, "<s>$1</s>");
    let mut s = ITALIC.replace_all(&s, "<i>$1</i>").into_owned();
    for (i, link) in links.iter().enumerate() {
        s = s.replace(&format!("\u{1}{i}\u{1}"), link);
    }
    s
}

fn lines_html(lines: &[&str]) -> String {
    lines.iter().map(|l| inline_html(l)).collect::<Vec<_>>().join("<br>")
}

/// Converts the editor text to the HTML stored as the Gmail signature (empty text gives `""`).
pub fn markdown_to_html(md: &str) -> String {
    let normalized = md.replace("\r\n", "\n");
    let mut out = String::new();
    let mut block: Vec<&str> = Vec::new();
    let flush = |block: &mut Vec<&str>, out: &mut String| {
        if block.is_empty() {
            return;
        }
        let lines = std::mem::take(block);
        if lines.iter().all(|l| l.trim() == "---") && lines.len() == 1 {
            out.push_str("<hr>");
        } else if lines.iter().all(|l| l.starts_with("- ") || l.starts_with("* ")) {
            out.push_str("<ul>");
            for l in &lines {
                out.push_str(&format!("<li>{}</li>", inline_html(&l[2..])));
            }
            out.push_str("</ul>");
        } else if lines.iter().all(|l| ORDERED.is_match(l)) {
            out.push_str("<ol>");
            for l in &lines {
                if let Some(c) = ORDERED.captures(l) {
                    out.push_str(&format!("<li>{}</li>", inline_html(&c[1])));
                }
            }
            out.push_str("</ol>");
        } else if lines.iter().all(|l| l.starts_with('>')) {
            let inner: Vec<&str> = lines.iter().map(|l| l[1..].trim_start()).collect();
            out.push_str(&format!("<blockquote>{}</blockquote>", lines_html(&inner)));
        } else {
            out.push_str(&format!("<p>{}</p>", lines_html(&lines)));
        }
    };
    for line in normalized.lines() {
        if line.trim().is_empty() {
            flush(&mut block, &mut out);
        } else {
            block.push(line.trim_end());
        }
    }
    flush(&mut block, &mut out);
    out
}

fn runs_markdown(p: &Para) -> String {
    let mut out = String::new();
    for run in &p.runs {
        let st = &run.style;
        let mut text = run.text.clone();
        if text.trim().is_empty() {
            out.push_str(&text);
            continue;
        }
        let lead = text.len() - text.trim_start().len();
        let trail = text.len() - text.trim_end().len();
        let core = text.trim().to_string();
        let mut core = core;
        if st.bold {
            core = format!("**{core}**");
        }
        if st.italic {
            core = format!("*{core}*");
        }
        if st.underline && st.link.is_none() {
            core = format!("__{core}__");
        }
        if st.strike {
            core = format!("~~{core}~~");
        }
        if let Some(href) = &st.link {
            core = format!("[{core}]({href})");
        }
        text = format!("{}{}{}", &run.text[..lead], core, &run.text[run.text.len() - trail..]);
        out.push_str(&text);
    }
    out
}

fn blocks_markdown(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) | Block::Heading { para: p, .. } => {
                let t = runs_markdown(p);
                let t = t.trim_matches('\n');
                out.push(t.to_string());
            }
            Block::Pre(s) => out.push(s.clone()),
            Block::Rule => out.push("---".into()),
            Block::Image(i) if !i.alt.is_empty() => out.push(i.alt.clone()),
            Block::Image(_) => {}
            Block::List { ordered, start, items } => {
                let lines: Vec<String> = items
                    .iter()
                    .enumerate()
                    .map(|(n, item)| {
                        let mut inner = Vec::new();
                        blocks_markdown(item, &mut inner);
                        let marker = if *ordered { format!("{}.", *start as usize + n) } else { "-".into() };
                        format!("{marker} {}", inner.join(" ").replace('\n', " "))
                    })
                    .collect();
                out.push(lines.join("\n"));
            }
            Block::Quote(c) => {
                let mut inner = Vec::new();
                blocks_markdown(c, &mut inner);
                out.push(inner.join("\n").lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n"));
            }
            Block::Group { blocks: c, .. } => blocks_markdown(c, out),
            Block::Table(t) => {
                for row in &t.rows {
                    let mut cells = Vec::new();
                    for c in row {
                        let mut inner = Vec::new();
                        blocks_markdown(&c.blocks, &mut inner);
                        cells.push(inner.join(" "));
                    }
                    out.push(cells.join("  "));
                }
            }
        }
    }
}

/// Loads a stored (sanitised) HTML signature into the editor's Markdown-ish text.
pub fn html_to_markdown(html: &str) -> String {
    if html.trim().is_empty() {
        return String::new();
    }
    let doc = parse_html(&strip_active_markup(html));
    let mut parts = Vec::new();
    blocks_markdown(&doc.blocks, &mut parts);
    // Adjacent empty parts (stray `<div><br></div>` spacers) collapse into one blank line.
    let mut out = String::new();
    for part in parts.iter().filter(|p| !p.trim().is_empty()) {
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.push_str(part.trim_end());
    }
    out
}

/// The preview of `md` as the document the mail-body renderer draws.
pub fn preview_document(md: &str) -> Document {
    parse_html(&markdown_to_html(md))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_breaks_and_emphasis() {
        assert_eq!(markdown_to_html("Hi **there**\nline two\n\n*bye*"), "<p>Hi <b>there</b><br>line two</p><p><i>bye</i></p>");
        assert_eq!(markdown_to_html(""), "");
    }

    #[test]
    fn escapes_html() {
        assert_eq!(markdown_to_html("<script>x</script> & co"), "<p>&lt;script&gt;x&lt;/script&gt; &amp; co</p>");
    }

    #[test]
    fn links_are_validated() {
        assert_eq!(markdown_to_html("[site](example.com)"), "<p><a href=\"https://example.com/\">site</a></p>");
        assert_eq!(markdown_to_html("[bad](javascript:alert(1))"), "<p>[bad](javascript:alert(1))</p>");
        assert_eq!(markdown_to_html("[a](https://x.test/a**b**c)"), "<p><a href=\"https://x.test/a**b**c\">a</a></p>");
    }

    #[test]
    fn lists_quotes_rules() {
        assert_eq!(markdown_to_html("- a\n- b"), "<ul><li>a</li><li>b</li></ul>");
        assert_eq!(markdown_to_html("1. a\n2. b"), "<ol><li>a</li><li>b</li></ol>");
        assert_eq!(markdown_to_html("> quoted"), "<blockquote>quoted</blockquote>");
        assert_eq!(markdown_to_html("---"), "<hr>");
    }

    #[test]
    fn roundtrip_of_simple_signature() {
        let md = "Kind regards,\n**Luca**\n\n[site](https://example.com/)";
        let back = html_to_markdown(&markdown_to_html(md));
        assert_eq!(back, md);
    }

    #[test]
    fn rich_gmail_html_loads() {
        let md = html_to_markdown("<div dir=\"ltr\">Best,<br><b>Luca</b></div><div><br></div>");
        assert_eq!(md, "Best,\n**Luca**");
    }
}
