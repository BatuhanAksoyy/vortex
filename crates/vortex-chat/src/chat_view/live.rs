//! The agent's process while the chat holds it.

use gpui_kit::Task;
use vortex_agent::SessionCommand;

/// A running agent process. Dropping it ends the process, which `driver`
/// sees to on its own then.
pub(super) struct LiveSession {
    /// How often its account had been signed in again as it started.
    pub renewals: u32,
    pub pid: Option<u32>,
    pub commands: async_channel::Sender<SessionCommand>,
    pub driver: Option<Task<()>>,
    pub _events: Task<()>,
}

impl LiveSession {
    /// Ends the process of `session`, if there is one, and waits until it is
    /// gone.
    pub fn end(session: Option<Self>) -> impl Future<Output = ()> {
        let driver = session.and_then(|mut session| {
            session.commands.close();
            session.driver.take()
        });
        async move {
            if let Some(driver) = driver {
                driver.await;
            }
        }
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        self.commands.close();
        if let Some(driver) = self.driver.take() {
            driver.detach();
        }
    }
}
