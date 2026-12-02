//! Sending a picture to the phone: in pieces the relay lets through, and
//! only the kinds a phone can show without risk.

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::ToPhone;

/// The most of a picture's file that goes to a phone. A bigger one stays in
/// Vortex: it would take many frames of the shared relay's quota.
pub const MAX_PICTURE: usize = 3 * 1024 * 1024;
/// A piece's bytes before base64; the frame stays well under the relay's
/// 256 KiB with the encoding and the JSON around it.
pub(crate) const PIECE: usize = 96 * 1024;

/// Whether a phone is sent a picture of this type. Not SVG, which can
/// carry script and links, and nothing the page could not show.
#[must_use]
pub fn allowed(media_type: &str) -> bool {
    matches!(
        media_type,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

/// The messages that bring one picture to the phone, or the one that says
/// it cannot.
#[must_use]
pub fn pieces(
    session: &str,
    entry: u64,
    index: u32,
    media_type: &str,
    data: &[u8],
) -> Vec<ToPhone> {
    if !allowed(media_type) || data.is_empty() || data.len() > MAX_PICTURE {
        return vec![ToPhone::PictureMissing {
            session: session.to_owned(),
            entry,
            index,
        }];
    }
    let parts = data.len().div_ceil(PIECE);
    data.chunks(PIECE)
        .enumerate()
        .map(|(part, bytes)| ToPhone::Picture {
            session: session.to_owned(),
            entry,
            index,
            media_type: media_type.to_owned(),
            part: u32::try_from(part).unwrap_or(u32::MAX),
            parts: u32::try_from(parts).unwrap_or(u32::MAX),
            data: STANDARD.encode(bytes),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the relay allows a frame, sealed with its tag and nonce around.
    const FRAME: usize = 256 * 1024;

    #[test]
    fn only_pictures_a_page_can_show_safely_are_sent() {
        for kind in ["image/png", "image/jpeg", "image/gif", "image/webp"] {
            assert!(allowed(kind), "{kind}");
        }
        for kind in [
            "image/svg+xml",
            "text/html",
            "image/png; x=1",
            "",
            "IMAGE/PNG",
        ] {
            assert!(!allowed(kind), "{kind}");
        }
    }

    #[test]
    fn a_big_picture_comes_in_pieces_each_under_the_relays_frame_and_they_make_the_file() {
        let data: Vec<u8> = (0..=250_u8).cycle().take(MAX_PICTURE).collect();
        let messages = pieces("c1", 7, 2, "image/png", &data);
        assert_eq!(messages.len(), MAX_PICTURE.div_ceil(PIECE));
        let mut joined = Vec::new();
        for (at, message) in messages.iter().enumerate() {
            assert!(serde_json::to_vec(message).unwrap().len() < FRAME - 1024);
            let ToPhone::Picture {
                part, parts, data, ..
            } = message
            else {
                panic!("not a picture: {message:?}");
            };
            assert_eq!((*part as usize, *parts as usize), (at, messages.len()));
            joined.extend(STANDARD.decode(data).unwrap());
        }
        assert_eq!(joined, data);
    }

    #[test]
    fn what_cannot_be_sent_is_said_to_be_missing() {
        let missing = |media: &str, data: &[u8]| {
            matches!(
                pieces("c1", 1, 0, media, data).as_slice(),
                [ToPhone::PictureMissing { .. }]
            )
        };
        assert!(missing("image/svg+xml", b"<svg/>"));
        assert!(missing("image/png", b""));
        assert!(missing("image/png", &vec![0; MAX_PICTURE + 1]));
        assert!(!missing("image/png", &vec![0; MAX_PICTURE]));
    }
}
