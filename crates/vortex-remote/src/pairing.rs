//! What the QR code carries, and the relay address built from it.

use anyhow::{Context as _, anyhow, bail};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};

pub(crate) const ROOM_BYTES: usize = 16;
pub(crate) const SECRET_BYTES: usize = 32;
const VERSION: &str = "1";
const INVITE_VERSION: &str = "2";

/// One paired phone: the room it meets Vortex in, and the secret only the
/// two of them know. Forgetting it revokes the phone.
#[derive(Clone, PartialEq, Eq)]
pub struct Pairing {
    room: [u8; ROOM_BYTES],
    secret: [u8; SECRET_BYTES],
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pairing").finish_non_exhaustive()
    }
}

impl Pairing {
    pub fn generate() -> anyhow::Result<Self> {
        let mut room = [0; ROOM_BYTES];
        let mut secret = [0; SECRET_BYTES];
        getrandom::fill(&mut room).map_err(|error| anyhow!("no randomness: {error}"))?;
        getrandom::fill(&mut secret).map_err(|error| anyhow!("no randomness: {error}"))?;
        Ok(Self { room, secret })
    }

    #[must_use]
    pub fn from_parts(room: [u8; ROOM_BYTES], secret: [u8; SECRET_BYTES]) -> Self {
        Self { room, secret }
    }

    pub(crate) fn secret(&self) -> &[u8; SECRET_BYTES] {
        &self.secret
    }

    /// The room's name in the relay's paths.
    #[must_use]
    pub fn room(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.room)
    }

    /// What the QR encodes. The secret is in the fragment, which a browser
    /// never sends, so the relay and its logs never see it.
    #[must_use]
    pub fn link(&self, relay: &str) -> String {
        let relay = relay.trim_end_matches('/');
        let secret = URL_SAFE_NO_PAD.encode(self.secret);
        format!("{relay}/#v={VERSION}&room={}&key={secret}", self.room())
    }

    /// The address Vortex's end of the room is reached at.
    pub fn socket_url(&self, relay: &str) -> anyhow::Result<String> {
        let relay = relay_address(relay)?;
        let socket = relay.replacen("http", "ws", 1);
        Ok(format!("{socket}/room/{}?role=desktop", self.room()))
    }

    /// Reads a link made by [`Pairing::link`].
    pub fn parse(link: &str) -> anyhow::Result<Self> {
        let (_, fragment) = link.split_once('#').context("the link has no fragment")?;
        let mut version = None;
        let (mut room, mut key) = (None, None);
        for pair in fragment.split('&') {
            match pair.split_once('=') {
                Some(("v", value)) => version = Some(value),
                Some(("room", value)) => room = Some(value),
                Some(("key", value)) => key = Some(value),
                _ => {}
            }
        }
        if version != Some(VERSION) {
            bail!("unknown link version");
        }
        let room = decode(room.context("no room")?)?;
        let secret = decode(key.context("no key")?)?;
        Ok(Self { room, secret })
    }
}

/// What a QR code carries: a short-lived, single-use invitation to pair,
/// with a room and a secret of its own. It is never the pairing: the phone
/// that is let in is handed a fresh one, so a copied code is worth nothing
/// once it has been used or has run out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite(Pairing);

impl Invite {
    pub fn generate() -> anyhow::Result<Self> {
        Pairing::generate().map(Self)
    }

    #[must_use]
    pub fn from_parts(room: [u8; ROOM_BYTES], secret: [u8; SECRET_BYTES]) -> Self {
        Self(Pairing::from_parts(room, secret))
    }

    pub(crate) fn secret(&self) -> &[u8; SECRET_BYTES] {
        self.0.secret()
    }

    /// The room's name in the relay's paths.
    #[must_use]
    pub fn room(&self) -> String {
        self.0.room()
    }

    /// What the QR encodes. A version of its own, so a phone app that does
    /// not know invitations reads it as no link of ours.
    #[must_use]
    pub fn link(&self, relay: &str) -> String {
        let relay = relay.trim_end_matches('/');
        let secret = URL_SAFE_NO_PAD.encode(self.0.secret);
        format!("{relay}/#v={INVITE_VERSION}&i={}&k={secret}", self.0.room())
    }

    /// The address Vortex's end of the invitation's room is reached at.
    pub fn socket_url(&self, relay: &str) -> anyhow::Result<String> {
        self.0.socket_url(relay)
    }

    /// Reads a link made by [`Invite::link`].
    pub fn parse(link: &str) -> anyhow::Result<Self> {
        let (_, fragment) = link.split_once('#').context("the link has no fragment")?;
        let (mut version, mut room, mut key) = (None, None, None);
        for pair in fragment.split('&') {
            match pair.split_once('=') {
                Some(("v", value)) => version = Some(value),
                Some(("i", value)) => room = Some(value),
                Some(("k", value)) => key = Some(value),
                _ => {}
            }
        }
        if version != Some(INVITE_VERSION) {
            bail!("not an invitation");
        }
        let room = decode(room.context("no room")?)?;
        let secret = decode(key.context("no key")?)?;
        Ok(Self::from_parts(room, secret))
    }
}

/// `text` as a relay's address without a trailing slash, if it is one:
/// `https://…`, or `http://` for a relay on this machine.
pub fn relay_address(text: &str) -> anyhow::Result<String> {
    let text = text.trim().trim_end_matches('/');
    let (secure, host) = match text.strip_prefix("https://") {
        Some(host) => (true, host),
        None => (false, text.strip_prefix("http://").unwrap_or_default()),
    };
    if host.is_empty() || host.contains(char::is_whitespace) || host.contains(['/', '?', '#']) {
        bail!("an address such as https://vortex-remote.example.workers.dev");
    }
    let name = host.split(':').next().unwrap_or(host);
    let local = matches!(name, "localhost" | "127.0.0.1");
    if !secure && !local {
        bail!("the relay must be reached over https://");
    }
    Ok(text.to_owned())
}

pub(crate) fn decode<const N: usize>(text: &str) -> anyhow::Result<[u8; N]> {
    let bytes = URL_SAFE_NO_PAD.decode(text).context("not base64")?;
    bytes
        .try_into()
        .map_err(|_| anyhow::anyhow!("wrong length"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_gives_back_its_pairing_and_keeps_the_secret_in_the_fragment() {
        let pairing = Pairing::generate().unwrap();
        let link = pairing.link("https://relay.example.dev/");
        let (before, _) = link.split_once('#').unwrap();
        assert_eq!(before, "https://relay.example.dev/");
        assert!(!before.contains(&URL_SAFE_NO_PAD.encode(pairing.secret)));
        assert_eq!(Pairing::parse(&link).unwrap(), pairing);
    }

    #[test]
    fn an_invitation_is_its_own_link_and_is_no_pairing() {
        let invite = Invite::generate().unwrap();
        let link = invite.link("https://relay.example.dev/");
        assert!(link.contains("#v=2&i="));
        assert_eq!(Invite::parse(&link).unwrap(), invite);
        assert!(
            Pairing::parse(&link).is_err(),
            "a pairing's reader refuses it"
        );
        let pairing = Pairing::from_parts([1; 16], [2; 32]).link("https://r.dev");
        assert!(
            Invite::parse(&pairing).is_err(),
            "and an invitation's reader a pairing"
        );
    }

    #[test]
    fn pairings_are_not_alike_and_bad_links_are_refused() {
        assert_ne!(Pairing::generate().unwrap(), Pairing::generate().unwrap());
        assert!(Pairing::parse("https://x/").is_err());
        assert!(Pairing::parse("https://x/#v=2&room=AA&key=AA").is_err());
        assert!(Pairing::parse("https://x/#v=1&room=AA&key=AA").is_err());
    }

    #[test]
    fn the_socket_address_follows_the_relays_scheme() {
        let pairing = Pairing::from_parts([1; 16], [2; 32]);
        let url = pairing.socket_url("https://r.dev").unwrap();
        assert_eq!(url, "wss://r.dev/room/AQEBAQEBAQEBAQEBAQEBAQ?role=desktop");
        assert!(pairing.socket_url("r.dev").is_err());
    }

    #[test]
    fn a_relay_address_is_https_or_this_machine() {
        assert_eq!(relay_address(" https://r.dev/ ").unwrap(), "https://r.dev");
        assert_eq!(
            relay_address("http://localhost:8787").unwrap(),
            "http://localhost:8787"
        );
        for bad in [
            "",
            "r.dev",
            "http://r.dev",
            "https://",
            "https://r.dev/x",
            "https://r d.dev",
        ] {
            assert!(relay_address(bad).is_err(), "{bad}");
        }
    }
}
