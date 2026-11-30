//! Converts OS-level `mailto:` links into a [`ComposeSeed`] the composer
//! understands, and extracts a `mailto:` argument from process argv (cold launch
//! and second-instance hand-over; port of `src/main/shell-mailto.ts`).

use gn_core::mailto::parse_mailto;
use gn_core::types::ComposeSeed;

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Turns a `mailto:` URL into the seed the composer opens with. The body is plain
/// text off the wire, so it is escaped to HTML here, once, on the way out.
/// `None` for anything that is not a `mailto:` URL.
pub fn mailto_to_compose_seed(url: &str) -> Option<ComposeSeed> {
    let parsed = parse_mailto(url)?;
    let mut seed = ComposeSeed::default();
    if !parsed.to.is_empty() {
        seed.to = Some(parsed.to);
    }
    seed.cc = parsed.cc.filter(|c| !c.is_empty());
    seed.subject = parsed.subject.filter(|s| !s.is_empty());
    seed.html = parsed.body.filter(|b| !b.is_empty()).map(|b| escape_html(&b).replace('\n', "<br>"));
    Some(seed)
}

/// The first argv entry that starts with `mailto:`.
pub fn find_mailto_arg<S: AsRef<str>>(argv: &[S]) -> Option<&str> {
    argv.iter().map(AsRef::as_ref).find(|a| a.starts_with("mailto:"))
}

/// The seed carried by an argv list, if any argument is a `mailto:` link.
pub fn seed_from_argv<S: AsRef<str>>(argv: &[S]) -> Option<ComposeSeed> {
    find_mailto_arg(argv).and_then(mailto_to_compose_seed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_compose_seed_with_the_body_escaped_to_html() {
        let seed = mailto_to_compose_seed("mailto:bob@example.com?subject=Hi&body=a%20%3C%3E%26%20b%0Aline2").unwrap();
        assert_eq!(
            seed,
            ComposeSeed {
                to: Some("bob@example.com".into()),
                subject: Some("Hi".into()),
                html: Some("a &lt;&gt;&amp; b<br>line2".into()),
                ..Default::default()
            }
        );
    }

    #[test]
    fn omits_fields_absent_from_the_mailto_url() {
        assert_eq!(
            mailto_to_compose_seed("mailto:bob@example.com"),
            Some(ComposeSeed { to: Some("bob@example.com".into()), ..Default::default() })
        );
    }

    #[test]
    fn carries_cc_and_quotes_in_the_body() {
        let seed = mailto_to_compose_seed("mailto:a@x.com?cc=c@x.com&body=%22hi%22").unwrap();
        assert_eq!(seed.cc.as_deref(), Some("c@x.com"));
        assert_eq!(seed.html.as_deref(), Some("&quot;hi&quot;"));
    }

    #[test]
    fn returns_none_for_a_non_mailto_url() {
        assert_eq!(mailto_to_compose_seed("https://example.com"), None);
    }

    #[test]
    fn find_mailto_arg_picks_the_mailto_entry_out_of_an_argv_list() {
        assert_eq!(
            find_mailto_arg(&["/usr/bin/gmail", "--flag", "mailto:bob@example.com"]),
            Some("mailto:bob@example.com")
        );
        assert_eq!(find_mailto_arg(&["/usr/bin/gmail", "--flag"]), None);
    }

    #[test]
    fn seed_from_argv_combines_both_steps() {
        let argv = vec!["app.exe".to_owned(), "mailto:ann@x.com?subject=Yo".to_owned()];
        assert_eq!(seed_from_argv(&argv).unwrap().subject.as_deref(), Some("Yo"));
        assert_eq!(seed_from_argv(&["app.exe"]), None);
    }
}
