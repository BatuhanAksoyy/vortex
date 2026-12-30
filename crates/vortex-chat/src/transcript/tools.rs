//! Tool calls and what comes of them, each in a row of its own or in the
//! card of the subagent that made it.

use vortex_agent::{AgentEvent, ToolCall};

use crate::escape_codes;

use super::{Change, Entry, Holder, Place, ToolResult, Transcript};

impl Transcript {
    pub(super) fn apply_tool_event(&mut self, event: AgentEvent) -> Change {
        match event {
            AgentEvent::ToolCall(call) => self.push_tool(call),
            AgentEvent::ToolOutput { id, text } => {
                self.tool_printed(&id, &escape_codes::without(&text))
            }
            AgentEvent::ToolInput { id, input } => self.tool_was_given(&id, input),
            AgentEvent::ToolResult {
                id,
                output,
                pictures,
                is_error,
                patch,
            } => self.finish_tool(
                &id,
                ToolResult {
                    output: escape_codes::without(&output).into_owned(),
                    pictures,
                    is_error,
                    patch,
                },
            ),
            _ => Change::default(),
        }
    }

    fn push_tool(&mut self, call: ToolCall) -> Change {
        if call.parent.is_some()
            && let Some(change) = self.push_step(call.clone())
        {
            return change;
        }
        let place = Place {
            row: self.entries.len(),
            holder: Holder::Row,
        };
        self.tools.insert(call.id.clone(), place);
        self.push(Entry::Tool { call, result: None })
    }

    fn finish_tool(&mut self, id: &str, result: ToolResult) -> Change {
        let Some(&Place { row, holder }) = self.tools.get(id) else {
            return Change::default();
        };
        let changed = match holder {
            Holder::Row => self.finish_row(row, result),
            Holder::Step(agent) => self.finish_step(agent, id, result),
            Holder::Card(agent) => self.finish_call(agent, result),
        };
        Change {
            updated: changed.then_some(row),
            appended: 0,
        }
    }

    fn finish_row(&mut self, row: usize, result: ToolResult) -> bool {
        let Some((id, Entry::Tool { result: slot, .. })) = self.entries.get_mut(row) else {
            return false;
        };
        *slot = Some(result);
        self.doing.printed.remove(id);
        self.times.end(*id, self.dating.next());
        true
    }
}
