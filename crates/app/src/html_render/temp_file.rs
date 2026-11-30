//! "Open in browser" fallback: writes a message's HTML to a temp file and opens it with the system
//! default handler, for mail the native renderer cannot do justice to. The page carries a locked-down CSP
//! so opening it can never run script or load remote content unless the caller opted into images.

use std::path::PathBuf;

use anyhow::{Context, Result};

/// Wraps a mail body into a standalone document. Scripts are blocked by CSP (`default-src 'none'`);
/// remote images are allowed only when `allow_remote_images` is set.
pub fn wrap_document(body_html: &str, allow_remote_images: bool) -> String {
    let img_src = if allow_remote_images { "img-src * data:" } else { "img-src data:" };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; {img_src}; style-src 'unsafe-inline'\">\
         <base target=\"_blank\">\
         <style>body{{font-family:system-ui;font-size:14px;line-height:1.7;color:#202124;margin:24px}}p{{margin:0 0 16px}}</style>\
         </head><body>{body_html}</body></html>"
    )
}

/// Writes `html` to `<temp>/gmail-native/<name>.html` and returns the path.
pub fn write_temp_html(name: &str, html: &str) -> Result<PathBuf> {
    let dir = std::env::temp_dir().join("gmail-native");
    std::fs::create_dir_all(&dir).context("creating temp dir")?;
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let path = dir.join(format!("{safe}.html"));
    std::fs::write(&path, html).context("writing temp html")?;
    Ok(path)
}

/// Opens the message body in the default browser.
pub fn open_in_browser(name: &str, body_html: &str, allow_remote_images: bool) -> Result<()> {
    let path = write_temp_html(name, &wrap_document(body_html, allow_remote_images))?;
    open::that_detached(&path).with_context(|| format!("opening {}", path.display()))
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn wrapped_document_blocks_scripts_and_gates_remote_images() {
        let blocked = wrap_document("<p>x</p>", false);
        assert!(blocked.contains("default-src 'none'; img-src data:;"));
        assert!(wrap_document("<p>x</p>", true).contains("img-src * data:"));
        assert!(blocked.contains("<p>x</p>"));
    }

    #[test]
    fn temp_files_get_a_safe_name() {
        let p = write_temp_html("../weird name?", "<p>hi</p>").unwrap();
        assert!(p.starts_with(std::env::temp_dir().join("gmail-native")));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "<p>hi</p>");
        std::fs::remove_file(p).ok();
    }
}
