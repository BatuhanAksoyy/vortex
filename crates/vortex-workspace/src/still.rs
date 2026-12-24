//! A picture read from its bytes, ready to draw, with what to say of it.

use std::{path::Path, sync::Arc};

use gpui_kit::{
    App, DevicePixels, Image, ImageFormat, RenderImage, SharedString, Size, SvgRenderer,
};

pub struct Still {
    pub image: Arc<RenderImage>,
    /// In pixels of its own.
    pub size: Size<f32>,
    /// `800 × 5000 · PNG · 212 KB`
    pub facts: SharedString,
}

impl Still {
    /// `None` when the bytes are no such picture. Takes a while for a large
    /// one, so it belongs off the main thread.
    pub fn read(format: ImageFormat, bytes: Vec<u8>, renderer: SvgRenderer) -> Option<Self> {
        let length = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        let image = Image::from_bytes(format, bytes);
        let image = image.to_image_data(renderer).ok()?;
        // More than a picture that can be drawn has.
        let pixels = |side: DevicePixels| f32::from(u16::try_from(side.0).unwrap_or(u16::MAX));
        let drawn = image.size(0).map(pixels);
        // Drawn at twice its size, to stay sharp.
        let size = if format == ImageFormat::Svg {
            drawn.map(|side| side / 2.)
        } else {
            drawn
        };
        let facts = format!(
            "{:.0} × {:.0} · {} · {}",
            size.width,
            size.height,
            format.extension().to_uppercase(),
            size_label(length)
        );
        Some(Self {
            image,
            size,
            facts: facts.into(),
        })
    }

    /// Lets go of it: GPUI keeps what it drew until told.
    pub fn drop_drawn(self, cx: &mut App) {
        cx.drop_image(self.image, None);
    }
}

/// The kind of picture the file at `path` is by its name.
pub fn format_of(path: &Path) -> Option<ImageFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match extension.as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "svg" => ImageFormat::Svg,
        "bmp" => ImageFormat::Bmp,
        "ico" => ImageFormat::Ico,
        "tif" | "tiff" => ImageFormat::Tiff,
        _ => return None,
    })
}

/// `212 KB`, `9.8 MB`.
pub fn size_label(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * KB;
    match bytes {
        0..KB => format!("{bytes} bytes"),
        KB..MB => format!("{} KB", bytes.div_ceil(KB)),
        _ => format!("{}.{} MB", bytes / MB, bytes % MB * 10 / MB),
    }
}

#[cfg(test)]
mod tests {
    use super::size_label;

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(size_label(12), "12 bytes");
        assert_eq!(size_label(1025), "2 KB");
        assert_eq!(size_label(10_276_045), "9.8 MB");
    }
}
