//! Attachments of a draft: reading files from disk into base64 `ComposeAttachment`s, guarding Gmail's
//! 25 MB ceiling and guessing MIME types. The size check runs on the file *metadata* before a single
//! byte is read, so a 300 MB video is refused instantly instead of being base64-encoded into memory
//! and then failing at the API once the composer has already closed (port of `addFiles` in
//! `Composer.tsx`). Pasted images (clipboard) arrive as bytes and share the same path.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use gn_core::ComposeAttachment;
use gn_core::attachment_limits::would_exceed_limit;

/// Why a set of files could not be attached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttachError {
    /// Adding them would push the message past Gmail's limit.
    TooLarge,
    /// A file could not be read (its name, for the message).
    Unreadable(String),
}

/// Raw bytes of a file the user picked, dropped or pasted.
#[derive(Debug, Clone)]
pub struct IncomingFile {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(|| "attachment".to_string(), |n| n.to_string_lossy().into_owned())
}

/// MIME type from the file name, `application/octet-stream` when unknown.
pub fn guess_mime(name: &str) -> String {
    mime_guess::from_path(name).first_or_octet_stream().essence_str().to_string()
}

/// Checks the total size of `paths` against the limit (metadata only) and reads them. Directories are
/// skipped. Runs on a background thread.
pub fn read_paths(current: &[ComposeAttachment], paths: &[PathBuf]) -> Result<Vec<IncomingFile>, AttachError> {
    let mut sizes = Vec::with_capacity(paths.len());
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        let meta = std::fs::metadata(path).map_err(|_| AttachError::Unreadable(file_name(path)))?;
        if meta.is_dir() {
            continue;
        }
        sizes.push(meta.len());
        files.push(path);
    }
    if would_exceed_limit(current, &sizes) {
        return Err(AttachError::TooLarge);
    }
    files
        .into_iter()
        .map(|path| {
            let name = file_name(path);
            let bytes = std::fs::read(path).map_err(|_| AttachError::Unreadable(name.clone()))?;
            Ok(IncomingFile { mime: guess_mime(&name), name, bytes })
        })
        .collect()
}

/// Whether `incoming` (raw byte sizes) fits next to `current`.
pub fn fits(current: &[ComposeAttachment], incoming: &[u64]) -> bool {
    !would_exceed_limit(current, incoming)
}

/// Base64-encodes a file for the payload.
pub fn encode(file: IncomingFile) -> ComposeAttachment {
    ComposeAttachment {
        filename: file.name,
        mime_type: file.mime,
        content_base64: base64::engine::general_purpose::STANDARD.encode(&file.bytes),
    }
}

/// A name for a pasted image: `image.png`, `image-2.png` ... avoiding the names already attached.
pub fn pasted_image_name(current: &[ComposeAttachment], ext: &str) -> String {
    let taken = |n: &str| current.iter().any(|a| a.filename == n);
    let first = format!("image.{ext}");
    if !taken(&first) {
        return first;
    }
    (2..).map(|i| format!("image-{i}.{ext}")).find(|n| !taken(n)).unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gn-attach-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn mime_guessing() {
        assert_eq!(guess_mime("a.pdf"), "application/pdf");
        assert_eq!(guess_mime("photo.PNG"), "image/png");
        assert_eq!(guess_mime("noext"), "application/octet-stream");
    }

    #[test]
    fn reads_and_encodes_files() {
        let path = temp_file("note.txt", b"hello");
        let files = read_paths(&[], std::slice::from_ref(&path)).unwrap();
        assert_eq!(files.len(), 1);
        let att = encode(files.into_iter().next().unwrap());
        assert_eq!(att.filename, "note.txt");
        assert_eq!(att.mime_type, "text/plain");
        assert_eq!(att.content_base64, "aGVsbG8=");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_file_is_unreadable_and_directories_are_skipped() {
        let missing = std::env::temp_dir().join("gn-attach-definitely-missing.bin");
        assert_eq!(read_paths(&[], &[missing]).unwrap_err(), AttachError::Unreadable("gn-attach-definitely-missing.bin".into()));
        assert!(read_paths(&[], &[std::env::temp_dir()]).unwrap().is_empty());
    }

    #[test]
    fn size_limit_counts_existing_attachments() {
        let big = ComposeAttachment { filename: "x".into(), mime_type: "x/y".into(), content_base64: "A".repeat(24 * 1024 * 1024 * 4 / 3) };
        assert!(fits(&[], &[25 * 1024 * 1024]));
        assert!(!fits(&[], &[25 * 1024 * 1024 + 1]));
        assert!(!fits(std::slice::from_ref(&big), &[2 * 1024 * 1024]));
        assert!(fits(std::slice::from_ref(&big), &[512 * 1024]));
    }

    #[test]
    fn pasted_images_get_unique_names() {
        let a = |n: &str| ComposeAttachment { filename: n.into(), mime_type: "image/png".into(), content_base64: String::new() };
        assert_eq!(pasted_image_name(&[], "png"), "image.png");
        assert_eq!(pasted_image_name(&[a("image.png")], "png"), "image-2.png");
        assert_eq!(pasted_image_name(&[a("image.png"), a("image-2.png")], "png"), "image-3.png");
    }
}
