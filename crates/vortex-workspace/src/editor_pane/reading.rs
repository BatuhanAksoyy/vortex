//! A file's text as the editor holds it, and back: the byte order mark some
//! Windows programs put first is not part of the text, and stays in the
//! file.

use std::path::Path;

use anyhow::Context as _;

use super::preview::Kind;

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const BINARY_SNIFF_BYTES: usize = 8 * 1024;
const BYTE_ORDER_MARK: &str = "\u{feff}";

/// What a file opens with.
pub struct Opened {
    /// None of it for a picture.
    pub text: String,
    /// The file is not UTF-8, and the text shows � for what it cannot read.
    /// Written back, that would take the place of the letters.
    pub lossy: bool,
}

pub(super) fn read_opened(path: &Path) -> anyhow::Result<Opened> {
    if Kind::of(Some(path)) == Kind::Image {
        return Ok(Opened {
            text: String::new(),
            lossy: false,
        });
    }
    let bytes = read(path)?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) => Opened {
            text: unmarked(text),
            lossy: false,
        },
        Err(error) => Opened {
            text: String::from_utf8_lossy(error.as_bytes()).into_owned(),
            lossy: true,
        },
    })
}

pub(super) fn read_text(path: &Path) -> anyhow::Result<String> {
    let text = String::from_utf8(read(path)?).context("file is not UTF-8 text")?;
    Ok(unmarked(text))
}

fn read(path: &Path) -> anyhow::Result<Vec<u8>> {
    let size = std::fs::metadata(path).context("cannot read file")?.len();
    if size > MAX_FILE_BYTES {
        anyhow::bail!("file is larger than {} MB", MAX_FILE_BYTES / 1024 / 1024);
    }
    let bytes = std::fs::read(path).context("cannot read file")?;
    if bytes.iter().take(BINARY_SNIFF_BYTES).any(|b| *b == 0) {
        anyhow::bail!("binary file");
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
        let opened = read_opened(&path).unwrap();
        assert!(opened.lossy);
        assert_eq!(opened.text, "// \u{fffd}ifre\n");
    }
}
