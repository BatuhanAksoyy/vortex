//! The running browser.

use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};

use anyhow::Context as _;
use async_channel::Receiver;
use serde_json::json;

use crate::{
    event::PageEvent,
    find::Installed,
    page::{Page, Viewport},
    popup,
    profile::Profile,
    transport::Transport,
};

/// The browser reads commands from descriptor 3 and writes to 4. The shell
/// puts its pipes there and becomes the browser; setting them up in this
/// process instead would take `unsafe`.
#[cfg(unix)]
const CONNECT: &str = r#"exec 3<&0 4>&1 </dev/null >/dev/null; exec "$@""#;

const ARGS: [&str; 10] = [
    "--headless=new",
    // A local server's self-signed certificate is the developer's own. A
    // browser with a window asks once and then lets frames of it load too;
    // without one, every frame of it is blocked.
    "--allow-insecure-localhost",
    // Else `navigator.webdriver` is set, which sign-in pages such as
    // Google's take for a bot and turn away.
    "--disable-blink-features=AutomationControlled",
    // Not a port, which any program on the machine could connect to.
    "--remote-debugging-pipe",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-extensions",
    "--disable-sync",
    "--disable-component-update",
    "--disable-background-networking",
];

/// How long the browser has to save its profile when it is closed.
const CLOSE_TIME: Duration = Duration::from_secs(3);

pub struct Chrome {
    child: Option<Child>,
    transport: Arc<Transport>,
    /// Where downloads arrive.
    received: Arc<Path>,
    /// Device pixels per page pixel in the frames.
    scale: f32,
}

impl Chrome {
    /// Starts `browser` with `profile`.
    pub fn launch(browser: &Installed, profile: &Profile, scale: f32) -> anyhow::Result<Self> {
        let profile = profile.path();
        let mut data = std::ffi::OsString::from("--user-data-dir=");
        data.push(profile);
        let args = [
            data,
            // Frames come in page pixels unless the whole browser is scaled.
            format!("--force-device-scale-factor={scale}").into(),
            "about:blank".into(),
        ];
        let (child, transport) =
            start(browser, &args).with_context(|| format!("cannot start {}", browser.name))?;
        transport.send("Target.setAutoAttach", &popup::hold_new(), None);
        let received = empty_folder(&profile.join("vortex-downloads"))?;
        // Under names of the browser's making, until they are complete.
        let downloads = json!({
            "behavior": "allowAndName",
            "downloadPath": received,
            "eventsEnabled": true,
        });
        transport.send("Browser.setDownloadBehavior", &downloads, None);
        Ok(Self {
            child: Some(child),
            transport,
            received: received.into(),
            scale,
        })
    }

    #[must_use]
    pub fn ended(&self) -> bool {
        self.transport.ended()
    }

    /// The browser's own process; its helpers run under it.
    #[must_use]
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    #[must_use]
    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub(crate) fn parts(&self) -> (Arc<Transport>, Arc<Path>) {
        (self.transport.clone(), self.received.clone())
    }

    /// Opens a blank page, whose events end when it or the browser does.
    pub async fn open_page(
        &self,
        viewport: Viewport,
    ) -> anyhow::Result<(Page, Receiver<PageEvent>)> {
        let (transport, received) = self.parts();
        Page::open(transport, received, viewport).await
    }
}

impl Drop for Chrome {
    /// Asked first, so it saves the profile; its pages' sign-ins are there.
    fn drop(&mut self) {
        self.transport.send("Browser.close", &json!({}), None);
        let Some(mut child) = self.child.take() else {
            return;
        };
        std::thread::spawn(move || {
            if !ends(&mut child) {
                let _ = child.kill();
                let _ = child.wait();
            }
        });
    }
}

/// The browser with `args` after Vortex's own, and the pipe it is driven
/// over: descriptors 3 and 4, which a shell puts its standard streams on.
#[cfg(unix)]
fn start(
    browser: &Installed,
    args: &[std::ffi::OsString],
) -> anyhow::Result<(Child, Arc<Transport>)> {
    let mut child = Command::new("/bin/sh")
        .args(["-c", CONNECT, "vortex-browser"])
        .arg(&browser.path)
        .args(ARGS)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let input = child.stdin.take().context("the browser has no input")?;
    let output = child.stdout.take().context("the browser has no output")?;
    Ok((child, Transport::start(input, output)))
}

/// The browser with `args` after Vortex's own, and the pipe it is driven
/// over: on Windows two inherited handles, which the browser is told by
/// number.
#[cfg(windows)]
fn start(
    browser: &Installed,
    args: &[std::ffi::OsString],
) -> anyhow::Result<(Child, Arc<Transport>)> {
    use vortex_sys::NoConsole as _;

    let pipes = vortex_sys::ChildPipes::new()?;
    let (reads, writes) = pipes.handles();
    let child = Command::new(&browser.path)
        .no_console()
        .args(ARGS)
        .arg(format!("--remote-debugging-io-pipes={reads},{writes}"))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let (input, output) = pipes.started();
    Ok((child, Transport::start(input, output)))
}

/// What an earlier run left in it is of no use.
fn empty_folder(path: &Path) -> anyhow::Result<PathBuf> {
    if path.exists() {
        std::fs::remove_dir_all(path)
            .with_context(|| format!("cannot empty {}", path.display()))?;
    }
    std::fs::create_dir(path).with_context(|| format!("cannot create {}", path.display()))?;
    Ok(path.to_path_buf())
}

/// Whether the process ends by itself in the time it has.
fn ends(child: &mut Child) -> bool {
    let step = Duration::from_millis(50);
    for _ in 0..CLOSE_TIME.as_millis() / step.as_millis() {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return true;
        }
        std::thread::sleep(step);
    }
    false
}
