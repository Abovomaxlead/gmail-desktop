//! Attachment preview-kind classifier. Decides which renderer the attachment
//! preview overlay should use (image/pdf/text/audio/video) for a given
//! attachment, or `None` for the no-preview file card. MIME type is
//! authoritative when specific; a generic/empty MIME falls back to sniffing the
//! filename extension.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewKind {
    Image,
    Pdf,
    Text,
    Audio,
    Video,
}

fn kind_for_extension(ext: &str) -> Option<PreviewKind> {
    use PreviewKind::*;
    Some(match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Image,
        "pdf" => Pdf,
        "txt" | "csv" | "log" | "md" | "xml" | "json" => Text,
        "mp3" | "wav" | "ogg" | "m4a" => Audio,
        "mp4" | "webm" => Video,
        _ => return None,
    })
}

pub fn preview_kind(mime_type: &str, filename: &str) -> Option<PreviewKind> {
    let lowered = mime_type.trim().to_lowercase();
    let mime = lowered.split(';').next().unwrap_or("").trim();
    if mime.starts_with("image/") {
        return Some(PreviewKind::Image);
    }
    if mime.starts_with("audio/") {
        return Some(PreviewKind::Audio);
    }
    if mime.starts_with("video/") {
        return Some(PreviewKind::Video);
    }
    if mime.starts_with("text/") {
        return Some(PreviewKind::Text);
    }
    match mime {
        "application/pdf" => Some(PreviewKind::Pdf),
        "application/json" | "application/xml" => Some(PreviewKind::Text),
        "" | "application/octet-stream" => {
            let dot = filename.rfind('.')?;
            if dot + 1 == filename.len() {
                return None;
            }
            kind_for_extension(&filename[dot + 1..].to_lowercase())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PreviewKind::*;

    #[test]
    fn cases() {
        let cases: &[(&str, &str, &str, Option<PreviewKind>)] = &[
            ("png by mime", "image/png", "photo.png", Some(Image)),
            ("jpeg by mime", "image/jpeg", "scan.jpeg", Some(Image)),
            ("svg counts as image", "image/svg+xml", "logo.svg", Some(Image)),
            ("pdf by mime", "application/pdf", "report.pdf", Some(Pdf)),
            ("plain text", "text/plain", "notes.txt", Some(Text)),
            ("html previews as source text", "text/html", "page.html", Some(Text)),
            ("csv is text", "text/csv", "rows.csv", Some(Text)),
            ("json is text", "application/json", "data.json", Some(Text)),
            ("xml is text", "application/xml", "feed.xml", Some(Text)),
            ("audio by mime", "audio/mpeg", "song.mp3", Some(Audio)),
            ("audio ogg", "audio/ogg", "clip.ogg", Some(Audio)),
            ("video by mime", "video/mp4", "clip.mp4", Some(Video)),
            ("video webm", "video/webm", "demo.webm", Some(Video)),
            ("mime parameters are stripped", "text/csv; charset=utf-8", "rows.csv", Some(Text)),
            ("mime matching is case-insensitive", "IMAGE/PNG", "photo.png", Some(Image)),
            ("octet-stream + .pdf", "application/octet-stream", "report.pdf", Some(Pdf)),
            ("octet-stream + uppercase image ext", "application/octet-stream", "scan.JPG", Some(Image)),
            ("octet-stream + .png", "application/octet-stream", "shot.png", Some(Image)),
            ("octet-stream + .csv", "application/octet-stream", "rows.csv", Some(Text)),
            ("octet-stream + .log", "application/octet-stream", "app.log", Some(Text)),
            ("octet-stream + .md", "application/octet-stream", "readme.md", Some(Text)),
            ("octet-stream + .xml", "application/octet-stream", "feed.xml", Some(Text)),
            ("octet-stream + .txt", "application/octet-stream", "notes.txt", Some(Text)),
            ("octet-stream + .json", "application/octet-stream", "data.json", Some(Text)),
            ("octet-stream + .m4a", "application/octet-stream", "voicemail.m4a", Some(Audio)),
            ("octet-stream + .mp4", "application/octet-stream", "video.mp4", Some(Video)),
            ("octet-stream + .svg does not preview", "application/octet-stream", "logo.svg", None),
            ("octet-stream + unknown ext", "application/octet-stream", "archive.zip", None),
            ("octet-stream + no extension", "application/octet-stream", "README", None),
            ("octet-stream + trailing dot", "application/octet-stream", "weird.", None),
            ("empty mime falls back to extension", "", "notes.md", Some(Text)),
            (
                "docx has no preview",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
                "letter.docx",
                None,
            ),
            (
                "xlsx has no preview",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "sheet.xlsx",
                None,
            ),
            ("zip has no preview", "application/zip", "bundle.zip", None),
            ("specific unknown mime wins over previewable extension", "application/vnd.something", "file.pdf", None),
        ];
        for (name, mime, filename, expected) in cases {
            assert_eq!(preview_kind(mime, filename), *expected, "{name}");
        }
    }
}
