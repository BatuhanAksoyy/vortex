//! What Vortex keeps of remote control between runs: whether it is on, the
//! relay, and the paired phone. Only the user, acting in Vortex's own dialog,
//! changes it: a project's settings file or an agent must not be able to point
//! the pairing code at a relay of their own, which would hand them the key.

use std::{io::Write as _, path::Path};

use anyhow::Context as _;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};

use crate::pairing::{Pairing, decode, relay_address};

/// The relay Vortex uses unless the user chose one of their own: the
/// maintainers' deployment of `web/`, empty until there is one. Only this
/// constant and the user, in the setup dialog, decide it; a project's
/// settings or an agent cannot.
pub const DEFAULT_RELAY: &str = "https://vortex-remote.info-7b3.workers.dev";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub enabled: bool,
    /// The user's own relay, a usable address, or empty for the default.
    pub relay: String,
    pub pairing: Option<Pairing>,
    /// The version of the relay Vortex deployed to the user's account, or
    /// empty for an address typed in.
    pub deployed: String,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct File {
    enabled: bool,
    relay: String,
    deployed: String,
    room: String,
    key: String,
}

impl Saved {
    /// What `path` keeps; nothing if there is no file or it is damaged.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        let file: File = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let pairing = match (decode(&file.room), decode(&file.key)) {
            (Ok(room), Ok(key)) => Some(Pairing::from_parts(room, key)),
            _ => None,
        };
        Self {
            enabled: file.enabled,
            relay: relay_address(&file.relay).unwrap_or_default(),
            pairing,
            deployed: file.deployed,
        }
    }

    /// Writes it where only this user can read it: the secret in it lets
    /// anyone who has it read and answer the sessions.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let (room, key) = self.pairing.as_ref().map_or_else(Default::default, |it| {
            (it.room(), URL_SAFE_NO_PAD.encode(it.secret()))
        });
        let file = File {
            enabled: self.enabled,
            relay: self.relay.clone(),
            deployed: self.deployed.clone(),
            room,
            key,
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut written = options
            .open(path)
            .context("cannot write remote control's state")?;
        written.write_all(serde_json::to_string(&file)?.as_bytes())?;
        Ok(())
    }

    /// The link the QR code carries, while a phone is paired and the relay
    /// is known.
    #[must_use]
    pub fn link(&self) -> Option<String> {
        let pairing = self.pairing.as_ref()?;
        let relay = self.in_use();
        (!relay.is_empty()).then(|| pairing.link(relay))
    }

    /// The relay in use: the user's own, else the default.
    #[must_use]
    pub fn in_use(&self) -> &str {
        self.in_use_or(DEFAULT_RELAY)
    }

    fn in_use_or<'a>(&'a self, default: &'a str) -> &'a str {
        if self.relay.is_empty() {
            default
        } else {
            &self.relay
        }
    }

    /// Goes back to the default relay. A phone paired through the user's own
    /// is unpaired.
    pub fn use_default(&mut self) {
        if self.in_use() != DEFAULT_RELAY {
            self.pairing = None;
        }
        self.relay.clear();
        self.deployed.clear();
    }

    /// Takes `text` as the relay's address. A phone paired through another
    /// relay is unpaired, as its code points there.
    pub fn set_relay(&mut self, text: &str) -> anyhow::Result<()> {
        let relay = relay_address(text)?;
        if relay != self.in_use() {
            self.pairing = None;
        }
        self.relay = relay;
        self.deployed.clear();
        Ok(())
    }

    /// Takes the relay Vortex deployed to the user's account as the relay,
    /// and turns remote control on. Its address is the user's own, from
    /// their own deploy, and a phone paired through another is unpaired.
    pub fn set_deployed(&mut self, address: &str, version: &str) -> anyhow::Result<()> {
        let relay = relay_address(address)?;
        if relay != self.in_use() {
            self.pairing = None;
        }
        self.relay = relay;
        version.clone_into(&mut self.deployed);
        self.enabled = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir()
            .join(format!("vortex-remote-{}-{name}", std::process::id()))
            .join("remote.json")
    }

    #[test]
    fn the_state_is_kept_for_this_user_only() {
        let path = temp("kept");
        let mut saved = Saved::default();
        saved.set_relay("https://r.dev/").unwrap();
        saved.enabled = true;
        saved.pairing = Some(Pairing::generate().unwrap());
        saved.save(&path).unwrap();
        assert_eq!(Saved::load(&path), saved);
        assert!(saved.link().unwrap().starts_with("https://r.dev/#v=1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::write(&path, "{").unwrap();
        assert_eq!(Saved::load(&path), Saved::default());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn another_relay_unpairs_the_phone_and_the_same_one_does_not() {
        let mut saved = Saved::default();
        saved.set_relay("https://a.dev").unwrap();
        saved.pairing = Some(Pairing::generate().unwrap());
        saved.set_relay("https://a.dev/").unwrap();
        assert!(saved.pairing.is_some(), "the same address");
        assert!(saved.set_relay("not an address").is_err());
        assert!(saved.pairing.is_some(), "a refused address changes nothing");
        saved.set_relay("https://b.dev").unwrap();
        assert!(saved.pairing.is_none());
        assert_eq!(saved.link(), None);
    }

    #[test]
    fn a_deployed_relay_turns_it_on_and_a_typed_one_forgets_the_deploy() {
        let mut saved = Saved::default();
        saved
            .set_deployed("https://a.me.workers.dev/", "1.4.0")
            .unwrap();
        assert!(saved.enabled);
        assert_eq!(
            (saved.relay.as_str(), saved.deployed.as_str()),
            ("https://a.me.workers.dev", "1.4.0")
        );
        saved.set_relay("https://mine.example").unwrap();
        assert_eq!(saved.deployed, "");
    }

    #[test]
    fn the_default_relay_is_used_until_the_user_chooses_another() {
        let mut saved = Saved::default();
        assert_eq!(saved.in_use_or("https://shared.dev"), "https://shared.dev");
        saved.set_relay("https://mine.dev").unwrap();
        assert_eq!(saved.in_use_or("https://shared.dev"), "https://mine.dev");
        saved.pairing = Some(Pairing::generate().unwrap());
        saved.use_default();
        assert_eq!(saved.relay, "");
        assert!(
            saved.pairing.is_none(),
            "a code for the user's relay no longer fits"
        );
    }

    #[test]
    fn a_relay_that_is_not_usable_is_not_kept() {
        let path = temp("bad");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, r#"{"enabled":true,"relay":"http://evil.example"}"#).unwrap();
        let saved = Saved::load(&path);
        assert!(saved.enabled);
        assert_eq!(saved.relay, "");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
