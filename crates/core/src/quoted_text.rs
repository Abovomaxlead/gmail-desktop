//! Splits a message body into the part the sender wrote and the quoted history
//! below it, so the reader can collapse the quote behind a "···" toggle the way
//! Gmail does. Pure and defensive: when no quote marker is found, or the split
//! would hide everything (a body that is nothing but a quote), the whole body
//! is returned as visible and nothing is collapsed.

use std::sync::LazyLock;

use regex::Regex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotedSplit {
    /// What the sender wrote — always rendered.
    pub visible: String,
    /// The quoted history, or empty when there is nothing to collapse.
    pub quoted: String,
}

impl QuotedSplit {
    fn whole(body: &str) -> Self {
        Self { visible: body.to_string(), quoted: String::new() }
    }
}

/// Markers that begin a quoted history, as emitted by the common clients. Each
/// is matched case-insensitively; the earliest hit in the body wins, so a Gmail
/// reply to an Outlook reply collapses at the outermost quote rather than the
/// inner one.
///
/// `<blockquote>` deliberately requires a cite/quote marker: a bare blockquote
/// is ordinary formatting and appears mid-message in newsletters.
static HTML_MARKERS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r#"(?i)<div[^>]*class=["'][^"']*gmail_quote"#,
        r#"(?i)<blockquote[^>]*type=["']cite["']"#,
        r#"(?i)<blockquote[^>]*class=["'][^"']*(?:gmail_quote|quote)"#,
        r#"(?i)<div[^>]*id=["'](?:appendonly|divRplyFwdMsg)["']"#,
        r#"(?i)<div[^>]*class=["'][^"']*(?:yahoo_quoted|protonmail_quote|moz-cite-prefix)"#,
        r"(?i)-{3,}\s*original message\s*-{3,}",
        r#"(?i)<div[^>]*name=["']quote["']"#,
    ]
    .iter()
    .map(|p| Regex::new(p).unwrap())
    .collect()
});

static SCRIPT_STYLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<script.*?</script>|<style.*?</style>").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static NBSP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)&nbsp;").unwrap());
static ENTITY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)&[a-z]+;|&#[0-9]+;").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

static ORIGINAL_BANNER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^-{3,}\s*original message\s*-{3,}$").unwrap());
static ATTRIBUTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^on\b.*\bwrote:$").unwrap());
static UNDERSCORES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^_{10,}$").unwrap());

/// Rough text content of an HTML fragment, for "is there anything left to
/// show?" checks only — not a sanitizer and never rendered.
fn text_of(html: &str) -> String {
    let s = SCRIPT_STYLE.replace_all(html, " ");
    let s = TAG.replace_all(&s, " ");
    let s = NBSP.replace_all(&s, " ");
    let s = ENTITY.replace_all(&s, " ");
    SPACES.replace_all(&s, " ").trim().to_string()
}

/// Split an HTML body at the first quoted-history marker. The quote is only
/// separated when the sender actually wrote something above it — otherwise the
/// reader would open on an empty message with everything hidden.
pub fn split_quoted_html(html: &str) -> QuotedSplit {
    let cut = HTML_MARKERS.iter().filter_map(|m| m.find(html).map(|f| f.start())).min();
    let Some(cut) = cut.filter(|&c| c > 0) else {
        return QuotedSplit::whole(html);
    };
    let (visible, quoted) = html.split_at(cut);
    // Nothing written above the quote, or nothing meaningful below it: keep the
    // body whole rather than offering a toggle that hides everything or nothing.
    if text_of(visible).is_empty() || text_of(quoted).is_empty() {
        return QuotedSplit::whole(html);
    }
    QuotedSplit { visible: visible.to_string(), quoted: quoted.to_string() }
}

/// A plain-text line that starts a quoted history: a '>' quote, an attribution
/// line ("On <date>, <someone> wrote:"), or a client's separator banner.
fn is_text_quote_start(line: &str) -> bool {
    let l = line.trim();
    l.starts_with('>') || ORIGINAL_BANNER.is_match(l) || ATTRIBUTION.is_match(l) || UNDERSCORES.is_match(l)
}

/// Split a plain-text body at the first quoted line. Mirrors
/// [`split_quoted_html`]'s guarantees: no split unless there is text above the
/// quote and content below it.
pub fn split_quoted_text(text: &str) -> QuotedSplit {
    let lines: Vec<&str> = text.split('\n').collect();
    let Some(at) = lines.iter().position(|l| is_text_quote_start(l)).filter(|&a| a > 0) else {
        return QuotedSplit::whole(text);
    };
    let visible = lines[..at].join("\n");
    let quoted = lines[at..].join("\n");
    if visible.trim().is_empty() || quoted.trim().is_empty() {
        return QuotedSplit::whole(text);
    }
    // Trailing blank lines before the quote are the sender's spacing, not content.
    QuotedSplit { visible: visible.trim_end().to_string(), quoted }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole(s: &str) -> QuotedSplit {
        QuotedSplit::whole(s)
    }

    #[test]
    fn html_splits_gmail_reply_at_gmail_quote() {
        let html = "<div>Sounds good.</div><div class=\"gmail_quote\"><blockquote>old mail</blockquote></div>";
        let s = split_quoted_html(html);
        assert_eq!(s.visible, "<div>Sounds good.</div>");
        assert!(s.quoted.contains("old mail"));
    }

    #[test]
    fn html_splits_at_cited_blockquote() {
        let html = "<p>Agreed.</p><blockquote type=\"cite\"><p>The original question</p></blockquote>";
        assert_eq!(split_quoted_html(html).visible, "<p>Agreed.</p>");
    }

    #[test]
    fn html_leaves_ordinary_blockquote_alone() {
        let html = "<p>Read this:</p><blockquote><p>a pull quote</p></blockquote><p>Thoughts?</p>";
        assert_eq!(split_quoted_html(html), whole(html));
    }

    #[test]
    fn html_splits_outlook_reply_header_div() {
        let html = "<p>Thanks.</p><div id=\"divRplyFwdMsg\"><b>From:</b> Ada</div><p>quoted</p>";
        assert_eq!(split_quoted_html(html).visible, "<p>Thanks.</p>");
    }

    #[test]
    fn html_splits_at_original_message_banner() {
        let html = "<p>OK.</p>-----Original Message-----<br>From: Ada";
        assert_eq!(split_quoted_html(html).visible, "<p>OK.</p>");
    }

    #[test]
    fn html_cuts_at_the_outermost_quote_when_nested() {
        let html = "<p>Latest.</p><div class=\"gmail_quote\"><p>mid</p><div id=\"divRplyFwdMsg\">oldest</div></div>";
        assert_eq!(split_quoted_html(html).visible, "<p>Latest.</p>");
    }

    #[test]
    fn html_does_not_collapse_when_nothing_but_a_quote() {
        let html = "<div class=\"gmail_quote\"><blockquote>only the quote</blockquote></div>";
        assert_eq!(split_quoted_html(html), whole(html));
    }

    #[test]
    fn html_does_not_collapse_when_only_markup_precedes_the_quote() {
        let html = "<div><br></div><div class=\"gmail_quote\">the quote</div>";
        assert_eq!(split_quoted_html(html), whole(html));
    }

    #[test]
    fn html_does_not_collapse_an_empty_quote_block() {
        let html = "<p>Body.</p><div class=\"gmail_quote\">   </div>";
        assert_eq!(split_quoted_html(html), whole(html));
    }

    #[test]
    fn html_without_quote_is_untouched() {
        let html = "<p>Just a note.</p>";
        assert_eq!(split_quoted_html(html), whole(html));
    }

    #[test]
    fn html_entity_only_content_does_not_count_as_something_to_show() {
        let html = "&nbsp;&nbsp;<div class=\"gmail_quote\">the quote</div>";
        assert_eq!(split_quoted_html(html), whole(html));
    }

    #[test]
    fn text_splits_at_first_quote_line() {
        let s = split_quoted_text("Yes, that works.\n\n> the original\n> second line");
        assert_eq!(s.visible, "Yes, that works.");
        assert_eq!(s.quoted, "> the original\n> second line");
    }

    #[test]
    fn text_splits_at_attribution_line() {
        let s = split_quoted_text("Done.\n\nOn Tue, 1 Jul 2026, Ada wrote:\nthe original");
        assert_eq!(s.visible, "Done.");
    }

    #[test]
    fn text_splits_at_long_underscore_separator() {
        assert_eq!(split_quoted_text("See below.\n____________________\nFrom: Ada").visible, "See below.");
    }

    #[test]
    fn text_does_not_collapse_a_body_that_opens_with_the_quote() {
        assert_eq!(split_quoted_text("> only quoted text"), whole("> only quoted text"));
    }

    #[test]
    fn text_does_not_collapse_when_only_blank_lines_precede() {
        assert_eq!(split_quoted_text("\n\n> quoted"), whole("\n\n> quoted"));
    }

    #[test]
    fn text_leaves_unquoted_body_untouched() {
        let t = "A short note.\nWith two lines.";
        assert_eq!(split_quoted_text(t), whole(t));
    }
}
