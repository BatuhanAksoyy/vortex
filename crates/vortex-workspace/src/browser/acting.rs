//! Doing what the agent asks on the page itself.

use std::time::Duration;

use anyhow::bail;
use gpui_kit::{AsyncWindowContext, Context, WeakEntity};
use vortex_bridge::{Browse, Content, Go, Reply, Shot};
use vortex_browser::{Page, Target};

use super::{Browser, activity::LOOK, agent::CAUTION, agent_questions::unless_asked, live::State};

/// How long a page may take to open or load before the agent is answered.
const PATIENCE: Duration = Duration::from_secs(20);
pub(super) const POLL: Duration = Duration::from_millis(100);
/// For what a click or a key sets off to begin.
const SETTLE: Duration = Duration::from_millis(400);

/// The agent's calls follow a window its page opened, as the user does.
const NEW_TAB: &str = " It opened a new tab, which is yours now; see browser_tabs.";

async fn page(this: &WeakEntity<Browser>, cx: &mut AsyncWindowContext) -> anyhow::Result<Page> {
    let polls = PATIENCE.as_millis() / POLL.as_millis();
    for _ in 0..polls {
        let page = this.update(cx, |this, cx| match &this.state {
            State::Open(open) => Ok(Some(open.page.clone())),
            State::Opening => Ok(None),
            State::PutAway => {
                this.open(this.url.clone(), cx);
                Ok(None)
            }
            State::Blank => Err(anyhow::anyhow!(
                "No page is open; open one with browser_navigate."
            )),
            State::Failed(message) => Err(anyhow::anyhow!("{message}")),
        })??;
        if let Some(page) = page {
            return Ok(page);
        }
        cx.background_executor().timer(POLL).await;
    }
    bail!("The browser did not open in time.")
}

/// Waits for the page to load, and says where it is.
async fn settled(page: &Page, cx: &mut AsyncWindowContext) -> String {
    let polls = PATIENCE.as_millis() / POLL.as_millis();
    for _ in 0..polls {
        let history = page.history().await.unwrap_or_default();
        if history.url != "about:blank" && page.loaded().await {
            return format!("The page is at {} ({}).", history.url, history.title);
        }
        cx.background_executor().timer(POLL).await;
    }
    "The page is still loading.".to_owned()
}

pub(super) async fn navigated(
    this: &WeakEntity<Browser>,
    already: Option<Page>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<Reply> {
    let page = match already {
        Some(page) => {
            let url = this.read_with(cx, |this, _| this.url.clone())?;
            if let Err(error) = page.navigate(&url).await {
                this.update(cx, |this, cx| this.on_not_opened(&url, &error, cx))?;
                return Err(error);
            }
            page
        }
        // Opening goes to the address by itself.
        None => page(this, cx).await?,
    };
    Ok(Reply::text(settled(&page, cx).await))
}

/// Does `request` on the page, unless the page asks the user something.
pub(super) async fn perform(
    this: &WeakEntity<Browser>,
    request: Browse,
    serial: u64,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<Reply> {
    let mut acting = cx.clone();
    let acting = act(this, request, serial, &mut acting);
    unless_asked(this, acting, cx).await
}

/// Shows the element the agent is about to use, long enough to be seen.
async fn aim(
    this: &WeakEntity<Browser>,
    page: &Page,
    node: i64,
    serial: u64,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<Target> {
    let target = page.locate(node).await?;
    this.update(cx, |this, cx| this.aim(serial, target.clone(), cx))?;
    cx.background_executor().timer(LOOK).await;
    Ok(target)
}

async fn act(
    this: &WeakEntity<Browser>,
    request: Browse,
    serial: u64,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<Reply> {
    let page = page(this, cx).await?;
    let windows = this.read_with(cx, |this, _| this.popups.opened)?;
    let done = match request {
        Browse::Snapshot => {
            let where_ = settled(&page, cx).await;
            let outline = page.snapshot().await?;
            return Ok(Reply::text(format!("{where_}\n\n{outline}\n\n{CAUTION}")));
        }
        Browse::Screenshot(shot) => return pictured(&page, shot).await,
        Browse::Evaluate { expression } => {
            let value = page.evaluate(&expression).await?;
            return Ok(Reply::text(format!("{value}\n{CAUTION}")));
        }
        Browse::Network {
            request: Some(number),
        } => {
            let asked = this.read_with(cx, |this, _| this.request_text(number))??;
            let body = page.response_body(&asked.id).await;
            return Ok(Reply::text(asked.with_body(body)));
        }
        Browse::Go(go) => {
            this.update(cx, |this, cx| this.go(go, cx))??;
            went(go)
        }
        Browse::View(view) => this.update(cx, |this, cx| {
            this.set_size(view.into(), cx);
            this.size_text()
        })?,
        on_element => used(this, &page, on_element, serial, cx).await?,
    };
    cx.background_executor().timer(SETTLE).await;
    let where_ = settled(&page, cx).await;
    let opened = this.read_with(cx, |this, _| this.popups.opened > windows)?;
    let note = if opened { NEW_TAB } else { "" };
    Ok(Reply::text(format!("{done} {where_}{note}")))
}

impl Browser {
    fn go(&mut self, go: Go, cx: &mut Context<Self>) -> anyhow::Result<()> {
        match go {
            Go::Back if !self.history.can_go_back() => bail!("There is no page to go back to."),
            Go::Forward if !self.history.can_go_forward() => {
                bail!("There is no page to go forward to.")
            }
            Go::Back => self.go_back(),
            Go::Forward => self.go_forward(),
            Go::Reload => self.reload(cx),
        }
        Ok(())
    }
}

fn went(go: Go) -> String {
    let went = match go {
        Go::Back => "Went back.",
        Go::Forward => "Went forward.",
        Go::Reload => "Reloaded.",
    };
    went.to_owned()
}

/// Uses an element, or the keyboard; what was done, naming the element.
async fn used(
    this: &WeakEntity<Browser>,
    page: &Page,
    request: Browse,
    serial: u64,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<String> {
    Ok(match request {
        Browse::Click { target } => {
            let target = aim(this, page, target, serial, cx).await?;
            page.click(&target).await?;
            this.update(cx, |this, cx| this.clicked(serial, cx))?;
            named("Clicked", &target)
        }
        Browse::Type {
            target: node,
            text,
            submit,
        } => {
            let target = aim(this, page, node, serial, cx).await?;
            page.fill_node(node, &text).await?;
            if submit {
                page.press("enter").await?;
            }
            named("Typed in", &target)
        }
        Browse::Choose {
            target: node,
            option,
        } => {
            let target = aim(this, page, node, serial, cx).await?;
            let chosen = page.choose_option(node, &option).await?;
            named(&format!("Chose “{chosen}” in"), &target)
        }
        Browse::Upload {
            target: node,
            files,
        } => {
            // Many are hidden behind a button of the page's own.
            let _ = aim(this, page, node, serial, cx).await;
            page.set_files(node, &files).await?;
            "Gave the page the files.".to_owned()
        }
        Browse::PressKey { key } => {
            page.press(&key).await?;
            format!("Pressed {key}.")
        }
        // Answered without the page.
        _ => String::new(),
    })
}

/// "Clicked “Save”.", or without the name when the element has none.
fn named(done: &str, target: &Target) -> String {
    if target.name.is_empty() {
        format!("{done} an element.")
    } else {
        format!("{done} “{}”.", target.name)
    }
}

async fn pictured(page: &Page, shot: Shot) -> anyhow::Result<Reply> {
    let (what, shot) = match shot {
        Shot::InView => ("the part of the page in view", page.screenshot().await?),
        Shot::Whole => ("the whole page", page.full_screenshot().await?),
        Shot::Element(node) => {
            page.locate(node).await?;
            ("the element", page.element_screenshot(node).await?)
        }
    };
    let picture = Content::Image {
        media_type: shot.media_type.to_owned(),
        data: shot.data,
    };
    Ok(Reply {
        content: vec![Content::Text(format!("A picture of {what}.")), picture],
        error: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_done_names_the_element() {
        let mut target = Target {
            name: "New note".into(),
            ..Target::default()
        };
        assert_eq!(named("Clicked", &target), "Clicked “New note”.");
        target.name.clear();
        assert_eq!(named("Clicked", &target), "Clicked an element.");
    }
}
