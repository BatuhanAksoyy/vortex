//! What a phone and Vortex say in an invitation's room: the phone asks to be
//! let in, and Vortex, once the user allows it, hands over a pairing of its
//! own. The room is the one the QR code names, so everything here is sealed
//! with the invitation's key; the grant is sealed once more with a key that
//! also depends on a value only the phone that asked has sent. The relay
//! passes a phone's frames to Vortex alone, so someone who takes the phone's
//! place in the room after the request has the invitation's key but not that
//! value, and cannot open the grant.

use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce, aead::Aead as _};
use anyhow::{Context as _, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use hkdf::Hkdf;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::pairing::{Invite, Pairing, decode};

/// How long the phone's value is.
pub const NONCE_BYTES: usize = 16;
/// The name a phone gives itself stops here; it is only a hint to the user.
pub const NAME_MAX: usize = 40;
const GRANT_INFO: &[u8] = b"vortex-remote v1 pair grant";
const CODE_INFO: &[u8] = b"vortex-remote v1 pair code";
const AEAD_NONCE_BYTES: usize = 12;

/// What the phone says in the room.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Claim {
    /// "Let me in": a name for itself, and `nonce`, the base64 of a fresh
    /// random value that binds what comes back to this request.
    PairClaim { name: String, nonce: String },
}

/// What Vortex says back, once the user allowed it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Grant {
    /// The pairing, sealed by [`seal_grant`].
    PairGrant { sealed: String },
}

/// `name` as shown to the user: no control characters, no longer than
/// [`NAME_MAX`] characters, never empty.
#[must_use]
pub fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(NAME_MAX)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        "A phone".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// The phone's value, from its claim.
pub fn parse_nonce(text: &str) -> anyhow::Result<[u8; NONCE_BYTES]> {
    decode(text)
}

fn derive<const N: usize>(
    invite: &Invite,
    nonce: &[u8; NONCE_BYTES],
    info: &[u8],
) -> anyhow::Result<[u8; N]> {
    let mut out = [0; N];
    Hkdf::<Sha256>::new(Some(nonce), invite.secret())
        .expand(info, &mut out)
        .map_err(|_| anyhow!("cannot derive a key"))?;
    Ok(out)
}

/// The six digits both screens show, so the user can see that the request
/// they are asked about came from the phone in their hand ("123 456").
pub fn code(invite: &Invite, nonce: &[u8; NONCE_BYTES]) -> anyhow::Result<String> {
    let bytes = derive::<4>(invite, nonce, CODE_INFO)?;
    let digits = u32::from_be_bytes(bytes) % 1_000_000;
    Ok(format!("{:03} {:03}", digits / 1000, digits % 1000))
}

fn grant_cipher(invite: &Invite, nonce: &[u8; NONCE_BYTES]) -> anyhow::Result<Aes256Gcm> {
    let key = derive::<32>(invite, nonce, GRANT_INFO)?;
    Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("cannot use the key"))
}

#[derive(Serialize, Deserialize)]
struct Handed {
    room: String,
    key: String,
}

/// `pairing` sealed for the phone whose claim carried `nonce`: the base64 of
/// a random AEAD nonce and the ciphertext.
pub fn seal_grant(
    invite: &Invite,
    nonce: &[u8; NONCE_BYTES],
    pairing: &Pairing,
) -> anyhow::Result<String> {
    let plain = serde_json::to_vec(&Handed {
        room: pairing.room(),
        key: URL_SAFE_NO_PAD.encode(pairing.secret()),
    })?;
    let mut once = [0; AEAD_NONCE_BYTES];
    getrandom::fill(&mut once).map_err(|error| anyhow!("no randomness: {error}"))?;
    let sealed = grant_cipher(invite, nonce)?
        .encrypt(&Nonce::from(once), plain.as_slice())
        .map_err(|_| anyhow!("cannot encrypt"))?;
    let mut bytes = once.to_vec();
    bytes.extend(sealed);
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The pairing in a grant, as the phone reads it.
pub fn open_grant(
    invite: &Invite,
    nonce: &[u8; NONCE_BYTES],
    sealed: &str,
) -> anyhow::Result<Pairing> {
    let bytes = URL_SAFE_NO_PAD.decode(sealed).context("not base64")?;
    let Some((once, ciphertext)) = bytes.split_first_chunk::<AEAD_NONCE_BYTES>() else {
        bail!("the grant is too short");
    };
    let plain = grant_cipher(invite, nonce)?
        .decrypt(&Nonce::from(*once), ciphertext)
        .map_err(|_| anyhow!("the grant is not for this request"))?;
    let handed: Handed = serde_json::from_slice(&plain)?;
    Ok(Pairing::from_parts(
        decode(&handed.room)?,
        decode(&handed.key)?,
    ))
}

#[cfg(test)]
mod tests;
