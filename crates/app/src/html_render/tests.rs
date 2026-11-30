//! Unit tests for the HTML-to-tree parser (the element tree the renderer lays out).

use core::prelude::v1::test;

use super::*;

fn para(b: &Block) -> &Para {
    match b {
        Block::Paragraph(p) | Block::Heading { para: p, .. } => p,
        other => panic!("not a paragraph: {other:?}"),
    }
}

#[test]
fn paragraphs_and_divs_become_blocks() {
    let d = parse_html("<p>First</p><p>Second</p><div>Third</div>");
    assert_eq!(d.blocks.len(), 3);
    assert_eq!(para(&d.blocks[0]).text(), "First");
    assert!(para(&d.blocks[0]).spaced);
    assert_eq!(para(&d.blocks[2]).text(), "Third");
    assert!(!para(&d.blocks[2]).spaced, "bare div text has no gap below");
}

#[test]
fn whitespace_collapses_like_css() {
    let d = parse_html("<div>  Hello \n   <b> world </b>  !  </div>");
    assert_eq!(para(&d.blocks[0]).text(), "Hello world !");
}

#[test]
fn br_inside_text_is_a_newline_but_a_trailing_br_is_not_a_line() {
    let d = parse_html("<div>one<br>two<br></div>");
    assert_eq!(para(&d.blocks[0]).text(), "one\ntwo");
    // A lone <br> is a blank line (Gmail's empty-line div).
    let blank = parse_html("<div>a</div><div><br></div><div>b</div>");
    assert_eq!(blank.blocks.len(), 3);
    assert_eq!(para(&blank.blocks[1]).text(), "");
}

#[test]
fn inline_formatting_is_tracked_per_run() {
    let d = parse_html(r##"<p>a <b>bold</b> <i>it</i> <u>un</u> <s>st</s> <font color="#ff0000">red</font> <span style="color: rgb(0, 128, 0)">grn</span></p>"##);
    let p = para(&d.blocks[0]);
    let find = |t: &str| p.runs.iter().find(|r| r.text.contains(t)).unwrap();
    assert!(find("bold").style.bold);
    assert!(find("it").style.italic);
    assert!(find("un").style.underline);
    assert!(find("st").style.strike);
    assert_eq!(find("red").style.color, Some(0xff0000));
    assert_eq!(find("grn").style.color, Some(0x008000));
    assert!(!find("a ").style.bold);
}

#[test]
fn inline_css_properties_are_honoured() {
    let d = parse_html(r##"<p style="text-align:center"><span style="font-weight:700;font-style:italic;text-decoration:underline line-through">x</span></p>"##);
    let p = para(&d.blocks[0]);
    assert_eq!(p.align, Align::Center);
    let s = &p.runs[0].style;
    assert!(s.bold && s.italic && s.underline && s.strike);
}

#[test]
fn links_keep_only_safe_schemes() {
    let d = parse_html(r##"<p><a href="https://example.com/x">site</a> <a href="javascript:alert(1)">bad</a> <a href="mailto:a@b.c">mail</a></p>"##);
    let p = para(&d.blocks[0]);
    let link = |t: &str| p.runs.iter().find(|r| r.text.contains(t)).unwrap().style.link.clone();
    assert_eq!(link("site").as_deref(), Some("https://example.com/x"));
    assert_eq!(link("bad"), None);
    assert_eq!(link("mail").as_deref(), Some("mailto:a@b.c"));
    assert!(p.runs.iter().find(|r| r.text == "site").unwrap().style.underline);
}

#[test]
fn scripts_styles_and_hidden_content_are_dropped() {
    let d = parse_html(
        r##"<head><title>t</title><style>p{}</style></head><script>alert(1)</script><p>ok</p>
           <div style="display:none">preheader</div><div hidden>h</div><span style="mso-hide:all">m</span><noscript>n</noscript>"##,
    );
    assert_eq!(d.plain_text(), "ok");
}

#[test]
fn headings_lists_quotes_pre_and_rules() {
    let d = parse_html("<h2>Title</h2><ul><li>one</li><li>two</li></ul><ol start=\"3\"><li>x</li></ol><blockquote><p>q</p></blockquote><pre>a\n  b</pre><hr>");
    assert!(matches!(&d.blocks[0], Block::Heading { level: 2, .. }));
    match &d.blocks[1] {
        Block::List { ordered, items, .. } => {
            assert!(!ordered);
            assert_eq!(items.len(), 2);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(&d.blocks[2], Block::List { ordered: true, start: 3, .. }));
    assert!(matches!(&d.blocks[3], Block::Quote(b) if b.len() == 1));
    assert_eq!(d.blocks[4], Block::Pre("a\n  b".into()));
    assert_eq!(d.blocks[5], Block::Rule);
}

#[test]
fn tables_become_rows_and_cells_and_single_cells_collapse() {
    let d = parse_html("<table><tr><td>a</td><td>b</td></tr><tr><td>c</td><td>d</td></tr></table>");
    match &d.blocks[0] {
        Block::Table(t) => {
            assert_eq!(t.rows.len(), 2);
            assert_eq!(t.rows[1].len(), 2);
            assert_eq!(para(&t.rows[1][1].blocks[0]).text(), "d");
        }
        other => panic!("{other:?}"),
    }
    let layout = parse_html(r##"<table width="600" align="center" bgcolor="#eeeeee"><tr><td><p>only</p></td></tr></table>"##);
    match &layout.blocks[0] {
        Block::Group { bg, max_width, center, blocks } => {
            assert_eq!((*bg, *max_width, *center), (Some(0xeeeeee), Some(600.0), true));
            assert_eq!(para(&blocks[0]).text(), "only");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn images_are_classified_and_tracking_pixels_dropped() {
    let d = parse_html(
        r##"<img src="cid:logo.png@01D" alt="Logo"><img src="https://x.test/a.png" width="120"><img src="data:image/png;base64,AAAA">
           <img src="https://t.test/pixel.gif" width="1" height="1"><img src="javascript:1">"##,
    );
    let imgs = d.images();
    assert_eq!(imgs.len(), 4);
    assert_eq!(imgs[0].kind(), ImageSrc::Cid("logo.png@01D"));
    assert_eq!(imgs[0].alt, "Logo");
    assert_eq!(imgs[1].kind(), ImageSrc::Remote("https://x.test/a.png"));
    assert_eq!(imgs[1].width, Some(120.0));
    assert!(matches!(imgs[2].kind(), ImageSrc::Data(_)));
    assert_eq!(imgs[3].kind(), ImageSrc::Unsupported);
}

#[test]
fn background_divs_become_groups() {
    let d = parse_html(r##"<div style="background-color:#f0f0f0">boxed</div><div>plain</div>"##);
    assert!(matches!(&d.blocks[0], Block::Group { bg: Some(0xf0f0f0), .. }));
    assert!(matches!(&d.blocks[1], Block::Paragraph(_)));
}

#[test]
fn plain_text_keeps_whitespace_and_linkifies() {
    let d = parse_text("Hello\n  world, see https://example.com/a?b=1. Bye");
    let p = para(&d.blocks[0]);
    assert!(p.preserve);
    assert_eq!(p.text(), "Hello\n  world, see https://example.com/a?b=1. Bye");
    let link = p.runs.iter().find(|r| r.style.link.is_some()).unwrap();
    assert_eq!(link.text, "https://example.com/a?b=1");
    assert!(parse_text("").blocks.is_empty());
}

#[test]
fn colours_parse() {
    use super::parse::parse_color;
    assert_eq!(parse_color("#fff"), Some(0xffffff));
    assert_eq!(parse_color("#1a73e8"), Some(0x1a73e8));
    assert_eq!(parse_color("rgb(255, 0, 128)"), Some(0xff0080));
    assert_eq!(parse_color("rgba(0,0,0,0)"), None);
    assert_eq!(parse_color("Navy"), Some(0x000080));
    assert_eq!(parse_color("transparent"), None);
}
