//! The encrypted frames between Vortex and the phone: a key for each
//! direction taken from the pairing's secret, and a counter that never goes
//! back, so a captured frame cannot be played again. Each end starts its
//! counter over when it restarts, so a frame also names the run it belongs
//! to by a random prefix, and a counter only has to rise within its run.

use aes_gcm::{Aes256Gcm, KeyInit as _, Nonce, aead::Aead as _};
use anyhow::{Context as _, anyhow, bail};
use hkdf::Hkdf;
use sha2::Sha256;

use crate::pairing::{Invite, Pairing};

const PREFIX_BYTES: usize = 4;
const COUNTER_BYTES: usize = 8;
/// How many of the other end's runs are remembered; an older run's frames
/// would be taken again, which takes this many restarts of the phone.
const RUNS_KEPT: usize = 32;
const KEY_BYTES: usize = 32;
const DESKTOP_TO_PHONE: &[u8] = b"vortex-remote v1 desktop->phone";
const PHONE_TO_DESKTOP: &[u8] = b"vortex-remote v1 phone->desktop";
/// An invitation's room has labels of its own, so a key made for it opens
/// nothing of a pairing's.
const INVITE_DESKTOP_TO_PHONE: &[u8] = b"vortex-remote v1 pair desktop->phone";
const INVITE_PHONE_TO_DESKTOP: &[u8] = b"vortex-remote v1 pair phone->desktop";

/// Which end of the pairing this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Desktop,
    Phone,
}

pub struct Channel {
    sending: Aes256Gcm,
    receiving: Aes256Gcm,
    prefix: [u8; PREFIX_BYTES],
    next: u64,
    /// For each run of the other end heard, the counter of its last frame
    /// opened; the next must be above it. Oldest first.
    seen: Vec<([u8; PREFIX_BYTES], u64)>,
}

impl Channel {
    pub fn new(pairing: &Pairing, side: Side) -> anyhow::Result<Self> {
        Self::with_prefix(pairing, side, random_prefix()?)
    }

    /// The channel of an invitation's room.
    pub fn for_invite(invite: &Invite, side: Side) -> anyhow::Result<Self> {
        let labels = (INVITE_DESKTOP_TO_PHONE, INVITE_PHONE_TO_DESKTOP);
        Self::build(invite.secret(), side, labels, random_prefix()?)
    }

    fn with_prefix(
        pairing: &Pairing,
        side: Side,
        prefix: [u8; PREFIX_BYTES],
    ) -> anyhow::Result<Self> {
        let labels = (DESKTOP_TO_PHONE, PHONE_TO_DESKTOP);
        Self::build(pairing.secret(), side, labels, prefix)
    }

    fn build(
        secret: &[u8; 32],
        side: Side,
        (from_desktop, from_phone): (&[u8], &[u8]),
        prefix: [u8; PREFIX_BYTES],
    ) -> anyhow::Result<Self> {
        let (sending, receiving) = match side {
            Side::Desktop => (from_desktop, from_phone),
            Side::Phone => (from_phone, from_desktop),
        };
        Ok(Self {
            sending: cipher(secret, sending)?,
            receiving: cipher(secret, receiving)?,
            prefix,
            next: 0,
            seen: Vec::new(),
        })
    }

    /// The frame to send for `plaintext`: the run's prefix and the counter,
    /// then the ciphertext and its tag.
    pub fn seal(&mut self, plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
        let counter = self.next;
        self.next = counter.checked_add(1).context("the counter is spent")?;
        let sealed = self
            .sending
            .encrypt(&nonce(self.prefix, counter), plaintext)
            .map_err(|_| anyhow!("cannot encrypt"))?;
        let mut frame = self.prefix.to_vec();
        frame.extend(counter.to_be_bytes());
        frame.extend(sealed);
        Ok(frame)
    }

    /// The plaintext of `frame`, if the other end sealed it and no frame of
    /// its run with a counter as high was opened before.
    pub fn open(&mut self, frame: &[u8]) -> anyhow::Result<Vec<u8>> {
        let (prefix, rest) = frame
            .split_first_chunk::<PREFIX_BYTES>()
            .context("the frame is too short")?;
        let (counter, sealed) = rest
            .split_first_chunk::<COUNTER_BYTES>()
            .context("the frame is too short")?;
        let counter = u64::from_be_bytes(*counter);
        let run = self.seen.iter().position(|(seen, _)| seen == prefix);
        if run.is_some_and(|run| counter <= self.seen[run].1) {
            bail!("the frame was seen before");
        }
        let plain = self
            .receiving
            .decrypt(&nonce(*prefix, counter), sealed)
            .map_err(|_| anyhow!("the frame is not from the paired phone"))?;
        if let Some(run) = run {
            self.seen[run].1 = counter;
        } else {
            if self.seen.len() == RUNS_KEPT {
                self.seen.remove(0);
            }
            self.seen.push((*prefix, counter));
        }
        Ok(plain)
    }
}

fn random_prefix() -> anyhow::Result<[u8; PREFIX_BYTES]> {
    let mut prefix = [0; PREFIX_BYTES];
    getrandom::fill(&mut prefix).map_err(|error| anyhow!("no randomness: {error}"))?;
    Ok(prefix)
}

fn cipher(secret: &[u8; 32], info: &[u8]) -> anyhow::Result<Aes256Gcm> {
    let mut key = [0; KEY_BYTES];
    Hkdf::<Sha256>::new(None, secret)
        .expand(info, &mut key)
        .map_err(|_| anyhow!("cannot derive a key"))?;
    Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("cannot use the key"))
}

/// The run's prefix and the counter, big-endian.
fn nonce(prefix: [u8; PREFIX_BYTES], counter: u64) -> Nonce<aes_gcm::aes::cipher::consts::U12> {
    let mut bytes = [0; 12];
    bytes[..PREFIX_BYTES].copy_from_slice(&prefix);
    bytes[PREFIX_BYTES..].copy_from_slice(&counter.to_be_bytes());
    Nonce::from(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairing() -> Pairing {
        Pairing::from_parts(
            [7; 16],
            std::array::from_fn(|i| u8::try_from(i).unwrap_or(0)),
        )
    }

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        bytes.iter().fold(String::new(), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
    }

    #[test]
    fn the_two_ends_read_each_other_but_not_themselves() {
        let pairing = pairing();
        let mut desktop = Channel::new(&pairing, Side::Desktop).unwrap();
        let mut phone = Channel::new(&pairing, Side::Phone).unwrap();
        let frame = desktop.seal(b"hello").unwrap();
        assert_eq!(phone.open(&frame).unwrap(), b"hello");
        let reply = phone.seal(b"hi").unwrap();
        assert_eq!(desktop.open(&reply).unwrap(), b"hi");
        let mut again = Channel::new(&pairing, Side::Desktop).unwrap();
        assert!(again.open(&frame).is_err(), "a key for each direction");
    }

    #[test]
    fn a_frame_is_not_taken_twice_nor_after_a_later_one() {
        let pairing = pairing();
        let mut desktop = Channel::new(&pairing, Side::Desktop).unwrap();
        let mut phone = Channel::new(&pairing, Side::Phone).unwrap();
        let first = desktop.seal(b"a").unwrap();
        let second = desktop.seal(b"b").unwrap();
        phone.open(&second).unwrap();
        assert!(phone.open(&first).is_err());
        assert!(phone.open(&second).is_err());
    }

    #[test]
    fn a_restarted_phone_is_heard_again_but_its_old_frames_are_not() {
        let pairing = pairing();
        let mut desktop = Channel::new(&pairing, Side::Desktop).unwrap();
        let mut phone = Channel::new(&pairing, Side::Phone).unwrap();
        let old = phone.seal(b"one").unwrap();
        desktop.open(&old).unwrap();
        let mut restarted = Channel::new(&pairing, Side::Phone).unwrap();
        let fresh = restarted.seal(b"two").unwrap();
        assert_eq!(desktop.open(&fresh).unwrap(), b"two");
        assert!(desktop.open(&old).is_err());
    }

    #[test]
    fn a_changed_frame_or_another_pairing_is_refused() {
        let mut desktop = Channel::new(&pairing(), Side::Desktop).unwrap();
        let mut phone = Channel::new(&pairing(), Side::Phone).unwrap();
        let mut frame = desktop.seal(b"secret").unwrap();
        let last = frame.len() - 1;
        frame[last] ^= 1;
        assert!(phone.open(&frame).is_err());
        assert!(phone.open(b"short").is_err());
        let other = Pairing::from_parts([7; 16], [9; 32]);
        let mut stranger = Channel::new(&other, Side::Phone).unwrap();
        let frame = desktop.seal(b"secret").unwrap();
        assert!(stranger.open(&frame).is_err());
    }

    /// The web client's test holds the same vector: the two ends must agree
    /// on the bytes, not only on themselves.
    #[test]
    fn a_frame_has_the_bytes_the_phone_expects() {
        let mut desktop = Channel::with_prefix(&pairing(), Side::Desktop, [1, 2, 3, 4]).unwrap();
        let frame = desktop.seal(b"hello").unwrap();
        assert_eq!(
            hex(&frame),
            "010203040000000000000000cc33bc1508c6349d11bfee148f4b2a7dbf7defbd7d"
        );
    }

    #[test]
    fn an_invitations_channel_is_not_a_pairings() {
        let secret: [u8; 32] = std::array::from_fn(|i| u8::try_from(i).unwrap_or(0));
        let invite = Invite::from_parts([7; 16], secret);
        let mut desktop = Channel::for_invite(&invite, Side::Desktop).unwrap();
        let mut phone = Channel::for_invite(&invite, Side::Phone).unwrap();
        let frame = desktop.seal(b"hello").unwrap();
        assert_eq!(phone.open(&frame).unwrap(), b"hello");
        let mut pairing_phone = Channel::new(&pairing(), Side::Phone).unwrap();
        assert!(
            pairing_phone.open(&frame).is_err(),
            "the same secret, other labels"
        );
    }

    /// The web client's test holds the same vector.
    #[test]
    fn an_invitation_frame_has_the_bytes_the_phone_expects() {
        let secret: [u8; 32] = std::array::from_fn(|i| u8::try_from(i).unwrap_or(0));
        let invite = Invite::from_parts([7; 16], secret);
        let labels: (&[u8], &[u8]) = (INVITE_DESKTOP_TO_PHONE, INVITE_PHONE_TO_DESKTOP);
        let mut desktop =
            Channel::build(invite.secret(), Side::Desktop, labels, [1, 2, 3, 4]).unwrap();
        let frame = desktop.seal(b"hello").unwrap();
        assert_eq!(
            hex(&frame),
            "010203040000000000000000cda2e94e1c160b9fc92b7953d50eeef264b2b204ef"
        );
    }
}
