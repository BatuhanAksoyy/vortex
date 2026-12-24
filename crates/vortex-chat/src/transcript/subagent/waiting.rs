//! What subagents wait for: the user's permission, or to be stopped.

use vortex_agent::PermissionRequest;

use super::{Entry, EntryId, StopAttempt, Subagent, Transcript};
use crate::{
    edit_diff::{self, EditDiff},
    tool_format,
};

impl Transcript {
    pub fn stop_asked(&mut self, id: EntryId) {
        if let Some(agent) = self.agents.0.get_mut(&id) {
            agent.stop = Some(StopAttempt::Asked);
        }
    }

    /// The tool `agent` waits for the user's permission to use.
    pub fn waits_for(&self, agent: &Subagent) -> Option<&str> {
        let asked =
            |request: &&PermissionRequest| request.subagent.as_ref() == Some(&agent.call.id);
        let request = self.pending.iter().find(asked)?;
        Some(&request.tool)
    }

    /// Drops the requests of subagents that ended, and the main agent's once
    /// its turn did: the CLI no longer waits for an answer.
    pub(in crate::transcript) fn drop_requests(&mut self, turn_ended: bool) {
        let agents = &self.agents;
        let runs = |call: &String| {
            let mut running = agents.iter().filter(|agent| agent.end.is_none());
            running.any(|agent| agent.call.id == *call)
        };
        self.pending.retain(|request| match &request.subagent {
            Some(call) => runs(call),
            None => !turn_ended,
        });
        self.mark_asking();
    }

    /// Has each subagent's card say whether it waits for an answer.
    pub(in crate::transcript) fn mark_asking(&mut self) {
        for agent in self.agents.0.values_mut() {
            let asks =
                |request: &PermissionRequest| request.subagent.as_ref() == Some(&agent.call.id);
            agent.asking = self.pending.iter().any(asks);
        }
    }

    /// The subagent that `request` comes from.
    pub fn asker(&self, request: &PermissionRequest) -> Option<&Subagent> {
        let call = request.subagent.as_ref()?;
        self.agents.iter().find(|agent| agent.call.id == *call)
    }

    /// Whether the card on show asks about the change row `id` is to make,
    /// and so shows its lines.
    pub fn is_on_card(&self, id: EntryId) -> bool {
        let Some(request) = self.pending.first() else {
            return false;
        };
        if request.subagent.is_some() || !edit_diff::is_edit(&request.tool) {
            return false;
        }
        let row = self.entries.iter().rev().find(|(entry, _)| *entry == id);
        let Some((_, Entry::Tool { call, result: None })) = row else {
            return false;
        };
        let file = tool_format::file_path(&call.input);
        // The files of a patch each have a row, and the card lists them all.
        if let Some(changes) = request.input.get("changes").and_then(|it| it.as_array()) {
            let mut files = changes.iter().map(tool_format::file_path);
            return edit_diff::is_edit(&call.name) && files.any(|asked| asked == file);
        }
        file == tool_format::file_path(&request.input)
            && EditDiff::of(&call.name, &call.input) == EditDiff::of(&request.tool, &request.input)
    }

    /// How many requests wait for an answer.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}
