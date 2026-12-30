//! Reading the conversations every harness stored for a folder into one
//! list.

use std::{path::Path, pin::Pin};

use vortex_agent::PastSession;
use vortex_chat::Backends;

/// The conversations of a folder, once they are read.
pub type Listing = Pin<Box<dyn Future<Output = Listed> + Send>>;

#[derive(Default)]
pub struct Listed {
    /// Most recently active first.
    pub sessions: Vec<PastSession>,
    /// The harnesses whose conversations could not be read.
    pub unread: Vec<&'static str>,
    /// Those whose CLI was not found.
    pub absent: Vec<&'static str>,
}

/// Every harness's conversations in `folder`; one that cannot list leaves
/// the others' listed.
pub fn merged(backends: &Backends, folder: &Path) -> Listing {
    let listings: Vec<_> = (backends.iter())
        .map(|backend| {
            let (agent, sessions) = (backend.name(), backend.past_sessions(folder));
            async move { (agent, sessions.await) }
        })
        .collect();
    Box::pin(async move {
        let mut all = Listed::default();
        for (agent, listed) in futures::future::join_all(listings).await {
            match listed {
                Ok(sessions) => all.sessions.extend(sessions),
                Err(error) if vortex_chat::is_not_installed(&error) => all.absent.push(agent),
                Err(error) => {
                    log::warn!("cannot list the sessions of {agent}: {error:#}");
                    all.unread.push(agent);
                }
            }
        }
        let newest = |session: &PastSession| std::cmp::Reverse(session.updated_at);
        all.sessions.sort_by_key(newest);
        all
    })
}
