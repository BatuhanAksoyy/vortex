//! The Keychain item a Claude Code sign-in lives in on macOS. It is named
//! after the credential store's path and outlives the store, so removing an
//! account has to delete it too.

use anyhow::Context as _;
use sha2::{Digest as _, Sha256};

/// The Keychain service Claude Code keeps the sign-in of the credential
/// store at `store` in: a digest of the path as the CLI was given it.
pub(crate) fn service(store: &str) -> String {
    let digest = Sha256::digest(store.as_bytes());
    let suffix = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    format!("Claude Code-credentials-{suffix:08x}")
}

/// Deletes the sign-in kept for the credential store at `store`. Nothing to
/// delete is not an error. Elsewhere than on macOS the sign-in is a file in
/// the store, which goes with it.
pub(crate) fn delete(store: &str) -> anyhow::Result<()> {
    /// What `security` exits with when no item matches.
    const NOT_FOUND: i32 = 44;
    if !cfg!(target_os = "macos") {
        return Ok(());
    }
    let service = service(store);
    // One service name can hold several items.
    loop {
        let output = std::process::Command::new("security")
            .args(["delete-generic-password", "-s", &service])
            .output()
            .context("cannot run `security`")?;
        match output.status.code() {
            Some(0) => {}
            Some(NOT_FOUND) => return Ok(()),
            _ => anyhow::bail!(
                "cannot delete the Keychain item {service}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        }
    }
}
