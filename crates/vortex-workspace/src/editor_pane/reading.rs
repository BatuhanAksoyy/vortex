//! A file's text as the editor holds it, and back: the byte order mark some
//! Windows programs put first is not part of the text, and stays in the
//! file.

use std::path::Path;

use anyhow::Context as _;

use super::preview::Kind;

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const BINARY_SNIFF_BYTES: usize = 8 * 1024;
const BYTE_ORDER_MARK: &str = "\u{feff}";

/// What the file at `path` opens as, with its text; an error when nothing is
/// there.
pub(super) fn read_opened(path: &Path) -> anyhow::Result<(Kind, String)> {
    let nothing = |kind| Ok((kind, String::new()));
    anyhow::ensure!(path.exists(), "it is not there");
    if path.is_dir() {
        return nothing(Kind::Unshown("It is a folder.".into()));
    }
    let kind = Kind::of(Some(path));
    if matches!(kind, Kind::Image) {
        return nothing(kind);
    }
    let bytes = match read(path) {
        Ok(bytes) => bytes,
        Err(error) => return nothing(Kind::Unshown(format!("{error:#}").into())),
    };
    Ok(match String::from_utf8(bytes) {
        Ok(text) => (kind, unmarked(text)),
        // The text shows � for what it cannot read. Written back, that would
        // take the place of the letters.
        Err(error) => (
            Kind::NotUtf8,
            String::from_utf8_lossy(error.as_bytes()).into_owned(),
        ),
    })
}

pub(super) fn read_text(path: &Path) -> anyhow::Result<String> {
    let text = String::from_utf8(read(path)?).context("file is not UTF-8 text")?;
    Ok(unmarked(text))
}

fn read(path: &Path) -> anyhow::Result<Vec<u8>> {
    let about = std::fs::metadata(path).context("It cannot be read")?;
    // Reading a pipe waits for someone to write to it.
    if !about.is_file() {
        anyhow::bail!("It is not a file with contents of its own.");
    }
    if about.len() > MAX_FILE_BYTES {
        anyhow::bail!(
            "It is larger than the {} MB Vortex opens.",
            MAX_FILE_BYTES / 1024 / 1024
        );
    }
    let bytes = std::fs::read(path).context("It cannot be read")?;
    // A PDF can go without a zero byte.
    let binary = bytes.iter().take(BINARY_SNIFF_BYTES).any(|b| *b == 0);
    if binary || bytes.starts_with(b"%PDF-") {
        anyhow::bail!("Vortex has no view for this kind of file.");
    }
    Ok(bytes)
}

fn unmarked(text: String) -> String {
    match text.strip_prefix(BYTE_ORDER_MARK) {
        Some(rest) => rest.to_owned(),
        None => text,
    }
}

/// Writes `text` over the file at `path`, whose byte order mark stays.
pub(super) fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    let marked = std::fs::read(path).is_ok_and(|old| old.starts_with(BYTE_ORDER_MARK.as_bytes()));
    if marked {
        std::fs::write(path, format!("{BYTE_ORDER_MARK}{text}"))
    } else {
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_byte_order_mark_stays_first_in_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "\u{feff}one\n").unwrap();
        assert_eq!(read_text(&path).unwrap(), "one\n");
        write_text(&path, "zero one\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "\u{feff}zero one\n"
        );
    }

    #[test]
    fn a_file_in_another_encoding_opens_as_well_as_it_can() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latin.ts");
        std::fs::write(&path, b"// \xfeifre\n").unwrap();
        let (kind, text) = read_opened(&path).unwrap();
        assert!(matches!(kind, Kind::NotUtf8));
        assert_eq!(text, "// \u{fffd}ifre\n");
    }

    #[test]
    fn a_file_with_no_view_says_what_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let opened = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            read_opened(&path).unwrap().0
        };
        let unshown = |kind| matches!(kind, Kind::Unshown(_));
        assert!(unshown(opened("clip.mp4", b"\0\0ftyp")));
        assert!(unshown(opened("spec.pdf", b"%PDF-1.4\n1 0 obj\n")));
        assert!(!unshown(opened("logo.png", b"\0")));
        assert!(read_opened(&dir.path().join("gone")).is_err());
    }
}
