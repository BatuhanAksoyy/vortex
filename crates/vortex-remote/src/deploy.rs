//! Putting the relay on the user's own Cloudflare account without a copy of
//! the repository: Vortex carries the relay's files, writes them to its data
//! folder, and has `wrangler` (which signs in through the browser) deploy
//! them. The address comes back through wrangler's output file.

use std::path::Path;

use anyhow::Context as _;

include!(concat!(env!("OUT_DIR"), "/relay_files.rs"));

/// The relay and phone app this Vortex carries.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Names the files this Vortex carries, so a relay deployed from other
/// files is known to be out of date, whether or not the version changed.
#[must_use]
pub fn bundle_id() -> String {
    use sha2::{Digest as _, Sha256};
    let mut hash = Sha256::new();
    for (name, bytes) in FILES {
        hash.update(name.as_bytes());
        hash.update(bytes);
    }
    hash.finalize()
        .iter()
        .take(8)
        .fold(String::new(), |mut id, byte| {
            use std::fmt::Write as _;
            let _ = write!(id, "{byte:02x}");
            id
        })
}

/// Pinned, so what runs is what was looked at.
const WRANGLER: &str = "wrangler@4.169.1";
/// Where wrangler appends what it did, one JSON object a line.
pub const OUTPUT_FILE: &str = "deploy-output.ndjson";

/// Writes the relay's files under `dir`, in place of what was there before.
pub fn write_files(dir: &Path) -> anyhow::Result<()> {
    for folder in ["src", "public"] {
        let old = dir.join(folder);
        if old.exists() {
            std::fs::remove_dir_all(&old)
                .with_context(|| format!("cannot clear {}", old.display()))?;
        }
    }
    for (name, bytes) in FILES {
        let path = dir.join(name);
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&path, bytes).with_context(|| format!("cannot write {}", path.display()))?;
    }
    let _ = std::fs::remove_file(dir.join(OUTPUT_FILE));
    Ok(())
}

/// What to type in a terminal to deploy the files in `dir`: wrangler asks
/// for the sign-in in the browser if it needs it, and asks the few questions
/// a first deploy has.
#[must_use]
pub fn command(dir: &Path) -> String {
    let output = dir.join(OUTPUT_FILE);
    let (dir, output) = (dir.to_string_lossy(), output.to_string_lossy());
    if cfg!(windows) {
        for_powershell(&dir, &output)
    } else {
        format!(
            "cd {} && env WRANGLER_OUTPUT_FILE_PATH={} npx --yes {WRANGLER} deploy",
            quote(&dir),
            quote(&output),
        )
    }
}

/// Windows' own PowerShell has no `&&`, and may not run the script that
/// `npx` alone is there.
fn for_powershell(dir: &str, output: &str) -> String {
    let quote = |text: &str| format!("'{}'", text.replace('\'', "''"));
    format!(
        "Set-Location -LiteralPath {}; $env:WRANGLER_OUTPUT_FILE_PATH={}; npx.cmd --yes \
         {WRANGLER} deploy",
        quote(dir),
        quote(output),
    )
}

/// `text` as one word for a POSIX or fish shell.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The relay's address in wrangler's output, once the deploy is done.
#[must_use]
pub fn deployed_url(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let entry: serde_json::Value = serde_json::from_str(line).ok()?;
        if entry.get("type")?.as_str()? != "deploy" {
            return None;
        }
        entry
            .get("targets")?
            .as_array()?
            .iter()
            .filter_map(|target| target.as_str())
            // Wrangler writes the scheme itself; one without is read the same.
            .map(|target| {
                if target.ends_with(".workers.dev") && !target.contains("://") {
                    format!("https://{target}")
                } else {
                    target.to_owned()
                }
            })
            .find_map(|target| crate::relay_address(&target).ok())
            .filter(|address| address.starts_with("https://") && address.ends_with(".workers.dev"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_of_the_relay_is_carried() {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
        let mut found = vec!["wrangler.jsonc".to_owned()];
        for folder in ["src", "public"] {
            for entry in std::fs::read_dir(web.join(folder)).unwrap() {
                found.push(format!(
                    "{folder}/{}",
                    entry.unwrap().file_name().to_string_lossy()
                ));
            }
        }
        let carried: Vec<&str> = FILES.iter().map(|(name, _)| *name).collect();
        for name in &found {
            assert!(carried.contains(&name.as_str()), "{name}");
        }
        assert_eq!(carried.len(), found.len());
    }

    #[test]
    fn the_files_are_written_afresh_and_the_command_names_them() {
        let dir = std::env::temp_dir().join(format!("vortex-relay-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("public")).unwrap();
        std::fs::write(dir.join("public/stale.js"), "old").unwrap();
        write_files(&dir).unwrap();
        assert!(!dir.join("public/stale.js").exists());
        assert!(dir.join("src/worker.js").is_file());
        assert!(dir.join("wrangler.jsonc").is_file());
        let command = command(&dir);
        assert!(
            command.contains(WRANGLER) && command.contains(OUTPUT_FILE),
            "{command}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn powershell_gets_a_command_of_its_own() {
        assert_eq!(
            for_powershell(r"C:\Ali's\relay", r"C:\Ali's\relay\out"),
            format!(
                r"Set-Location -LiteralPath 'C:\Ali''s\relay'; $env:WRANGLER_OUTPUT_FILE_PATH='C:\Ali''s\relay\out'; npx.cmd --yes {WRANGLER} deploy"
            )
        );
    }

    #[test]
    fn the_address_is_read_from_the_deploy_entry_only() {
        let output = concat!(
            r#"{"type":"wrangler-session","version":1}"#,
            "\n",
            r#"{"type":"deploy","version":1,"targets":["https://vortex-remote.me.workers.dev"]}"#,
            "\n",
        );
        assert_eq!(
            deployed_url(output).as_deref(),
            Some("https://vortex-remote.me.workers.dev")
        );
        let bare = r#"{"type":"deploy","targets":["vortex-remote.me.workers.dev"]}"#;
        assert_eq!(
            deployed_url(bare).as_deref(),
            Some("https://vortex-remote.me.workers.dev")
        );
        assert_eq!(
            deployed_url(r#"{"type":"deploy","targets":["https://evil.example"]}"#),
            None
        );
        assert_eq!(
            deployed_url(r#"{"type":"version-upload","targets":["https://a.b.workers.dev"]}"#),
            None
        );
        assert_eq!(deployed_url("not json\n"), None);
    }

    #[test]
    fn the_bundle_has_one_id_for_these_files() {
        let id = bundle_id();
        assert_eq!(id.len(), 16);
        assert_eq!(id, bundle_id());
    }

    #[test]
    fn a_path_with_a_quote_is_one_word() {
        assert_eq!(quote("/a b/it's"), "'/a b/it'\\''s'");
    }

    /// The real wrangler, installed in `web/`, accepts the files as Vortex
    /// writes them. It needs Node and signs in to nothing.
    #[test]
    #[ignore = "needs `npm install` in web/ and Node"]
    fn wrangler_accepts_the_files_in_a_dry_run() {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
        let dir = std::env::temp_dir().join(format!("vortex-relay-dry-{}", std::process::id()));
        write_files(&dir).unwrap();
        let status = std::process::Command::new(web.join("node_modules/.bin/wrangler"))
            .args(["deploy", "--dry-run"])
            .current_dir(&dir)
            .status()
            .unwrap();
        let _ = std::fs::remove_dir_all(dir);
        assert!(status.success());
    }
}
