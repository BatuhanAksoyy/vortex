//! Reading what each chat's agent runs, for the chats and the sidebar to
//! show, and the page of every agent's processes over the whole window.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, AsyncApp, Context, Entity, EntityId, Global, SharedString, Subscription, Task,
    TestSupportExt, WeakEntity, Window, anchored,
    component::{ActiveTheme, TITLE_BAR_HEIGHT},
    deferred, div, point, px,
};
use vortex_services::Monitor;

use super::Workspace;
use vortex_chat::{
    AgentProcesses, ProcessMeter, ProcessMeterEvent, ProcessesDialog, ProcessesDialogEvent,
};

/// How often the processes are read again. CPU use is measured over this
/// time; reading the whole process table costs a few milliseconds.
const REFRESH: Duration = Duration::from_secs(2);

/// While Vortex is in the background no one reads the figures, so they are
/// read less often.
const REFRESH_AWAY: Duration = Duration::from_secs(10);

type Roots = Vec<(SharedString, u32)>;

/// The agents each window runs. The reading is shared by every window, so
/// each reads all of them, or the windows would take turns showing their own.
#[derive(Default)]
struct WindowsRoots(Vec<(EntityId, Roots)>);

impl Global for WindowsRoots {}

impl WindowsRoots {
    fn set(&mut self, window: EntityId, roots: Roots) {
        self.0.retain(|(id, _)| *id != window);
        self.0.push((window, roots));
        // In a fixed order, or the same reading would look different.
        self.0.sort_by_key(|(id, _)| id.as_u64());
    }

    fn clear(&mut self, window: EntityId) {
        self.0.retain(|(id, _)| *id != window);
    }

    fn all(&self) -> Roots {
        self.0.iter().flat_map(|(_, roots)| roots.clone()).collect()
    }
}

impl Workspace {
    /// Opens the page when the status bar's meter is clicked.
    pub(super) fn watch_meter(
        meter: &Entity<ProcessMeter>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(meter, window, |this, _, event, window, cx| match event {
            ProcessMeterEvent::Open => this.open_processes(window, cx),
        })
    }

    pub(super) fn open_processes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.new(|cx| ProcessesDialog::all(window, cx));
        let closed = cx.subscribe_in(&page, window, |this, _, event, window, cx| match event {
            ProcessesDialogEvent::Close => this.close_processes(window, cx),
        });
        window.focus(&page.read(cx).focus_handle(), cx);
        self.processes_page = Some((page, closed));
        cx.notify();
    }

    fn close_processes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.processes_page.take().is_some() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    /// The page over everything in the window under the title bar, chats
    /// included; the title bar stays clear for the window's own buttons.
    pub(super) fn render_processes(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let (page, _) = self.processes_page.as_ref()?;
        let size = window.viewport_size();
        let overlay = div()
            .id("all-processes-overlay")
            .test_support()
            .occlude()
            .w(size.width)
            .h(size.height - TITLE_BAR_HEIGHT)
            .p_4()
            .bg(cx.theme().overlay)
            .child(page.clone());
        Some(
            deferred(
                anchored()
                    .position(point(px(0.), TITLE_BAR_HEIGHT))
                    .child(overlay),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    pub(super) fn watch_processes(cx: &mut Context<Self>) -> Task<()> {
        let window = cx.entity_id();
        cx.on_release(move |_, cx| cx.default_global::<WindowsRoots>().clear(window))
            .detach();
        cx.spawn(async move |this, cx| {
            let mut monitor = Monitor::new();
            while let Some(current) = monitor {
                monitor = tick(&this, current, cx).await;
                let wait = cx.update(next_read);
                cx.background_executor().timer(wait).await;
            }
        })
    }

    fn show_processes(
        &self,
        (agents, own): (Vec<AgentProcesses>, Option<vortex_services::ProcessInfo>),
        cx: &mut Context<Self>,
    ) {
        self.processes
            .update(cx, |processes, cx| processes.show(agents, own, cx));
    }
}

/// One reading, shown; `None` once the workspace is gone. The
/// process table is read on a background thread since that takes a while.
async fn tick(
    this: &WeakEntity<Workspace>,
    mut monitor: Monitor,
    cx: &mut AsyncApp,
) -> Option<Monitor> {
    let roots = this
        .update(cx, |this, cx| {
            let (own, window) = (this.agent_roots(cx), cx.entity_id());
            let all = cx.default_global::<WindowsRoots>();
            all.set(window, own);
            all.all()
        })
        .ok()?;
    let (monitor, agents) = cx
        .background_spawn(async move {
            // With no agent running there is nothing to read the table for,
            // only Vortex itself.
            if roots.is_empty() {
                monitor.refresh_own();
            } else {
                monitor.refresh();
            }
            let own = monitor.own();
            let agents = read(&monitor, roots);
            (monitor, (agents, own))
        })
        .await;
    this.update(cx, |this, cx| this.show_processes(agents, cx))
        .ok()?;
    Some(monitor)
}

fn next_read(cx: &mut App) -> Duration {
    if cx.active_window().is_some() {
        REFRESH
    } else {
        REFRESH_AWAY
    }
}

/// The trees under each running agent, leaving out one that has ended.
fn read(monitor: &Monitor, roots: Vec<(SharedString, u32)>) -> Vec<AgentProcesses> {
    roots
        .into_iter()
        .map(|(title, pid)| AgentProcesses {
            title,
            processes: monitor.tree(pid),
        })
        .filter(|agent| !agent.processes.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots(name: &'static str, pid: u32) -> Roots {
        vec![(SharedString::from(name), pid)]
    }

    #[test]
    fn every_window_reads_the_roots_of_all_of_them() {
        let (first, second) = (EntityId::from(1_u64), EntityId::from(2_u64));
        let mut windows = WindowsRoots::default();
        windows.set(second, roots("b", 20));
        windows.set(first, roots("a", 10));
        assert_eq!(windows.all(), [roots("a", 10), roots("b", 20)].concat());
        windows.set(first, roots("a", 11));
        assert_eq!(windows.all(), [roots("a", 11), roots("b", 20)].concat());
        windows.clear(first);
        assert_eq!(windows.all(), roots("b", 20));
    }
}
