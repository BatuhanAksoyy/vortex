//! Deploying the relay to the user's Cloudflare account, and taking its
//! address when wrangler reports it.

use std::time::Duration;

use gpui_kit::{AnyWindowHandle, Context};
use vortex_remote::deploy;

use super::{Deployed, Hub};

/// How often the output file is looked at.
const POLL: Duration = Duration::from_secs(1);
/// A deploy that has not finished by then is given up on.
const GIVE_UP: Duration = Duration::from_mins(20);

impl Hub {
    /// Writes the relay's files and returns what to type to deploy them.
    /// The address is taken once wrangler reports it; the terminal itself is
    /// the user's to watch, answer in and close.
    pub fn start_deploy(
        &mut self,
        window: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<String> {
        let dir = self
            .data_dir
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("no data folder"))?
            .join("relay");
        deploy::write_files(&dir)?;
        let output = dir.join(deploy::OUTPUT_FILE);
        let watching = cx.spawn(async move |this, cx| {
            let mut waited = Duration::ZERO;
            let mut url = None;
            while url.is_none() && waited < GIVE_UP {
                cx.background_executor().timer(POLL).await;
                waited += POLL;
                let text = std::fs::read_to_string(&output).unwrap_or_default();
                url = deploy::deployed_url(&text);
            }
            let _ = this.update(cx, |this, cx| match url {
                Some(url) => this.deployed_at(&url, cx),
                None => this.stop_deploy(cx),
            });
        });
        self.deploying = Some((watching, window));
        cx.notify();
        Ok(deploy::command(&dir))
    }

    /// Stops waiting for the deploy.
    pub fn stop_deploy(&mut self, cx: &mut Context<Self>) {
        self.deploying = None;
        cx.notify();
    }

    fn deployed_at(&mut self, url: &str, cx: &mut Context<Self>) {
        let asked = self.deploying.take().map(|(_, window)| window);
        let result = self.change(|saved| saved.set_deployed(url, &deploy::bundle_id()), cx);
        match (result, asked) {
            (Ok(()), Some(window)) => cx.emit(Deployed { window }),
            (Err(error), _) => log::warn!("cannot keep the deployed relay: {error:#}"),
            (Ok(()), None) => {}
        }
        cx.notify();
    }

    /// Whether the relay Vortex deployed is of an older Vortex than this.
    #[must_use]
    pub fn relay_is_old(&self) -> bool {
        !self.saved.deployed.is_empty() && self.saved.deployed != deploy::bundle_id()
    }
}
