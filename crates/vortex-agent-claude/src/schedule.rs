//! What the model set itself to do later with the scheduling tools. The CLI
//! keeps it in its process, and says nothing when a job is due but that a
//! turn starts, so the time each is due is all there is to go by.

use std::{
    collections::HashMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use vortex_agent::{AgentEvent, Scheduled};

use crate::wire::{ToolUseFields, ToolUseResult};

#[derive(Default)]
pub(crate) struct Schedule {
    /// When each job is due, by its id; `None` for one that repeats.
    jobs: HashMap<String, Option<SystemTime>>,
    /// The next wakeup asked for.
    wakeup: Option<SystemTime>,
    told: Scheduled,
}

impl Schedule {
    /// How long there is something to wait for, once `result` changes it.
    pub(crate) fn follow(&mut self, result: Option<&ToolUseResult>) -> Option<AgentEvent> {
        let Some(ToolUseResult::Fields(fields)) = result else {
            return None;
        };
        self.take(fields);
        let now = self.scheduled();
        (now != self.told).then(|| {
            self.told = now;
            AgentEvent::Scheduled(now)
        })
    }

    fn take(&mut self, fields: &ToolUseFields) {
        if let Some(due) = fields.scheduled_for {
            self.wakeup = Some(time(due));
        }
        if let Some(jobs) = &fields.jobs {
            self.jobs.clear();
            for job in jobs {
                self.add(&job.id, job.recurring, job.next_fire_at);
            }
        }
        let Some(id) = &fields.id else {
            return;
        };
        if fields.next_fire_at.is_some() {
            self.add(id, fields.recurring == Some(true), fields.next_fire_at);
        } else {
            // Deleting one tells nothing but its id.
            self.jobs.remove(id);
        }
    }

    fn add(&mut self, id: &str, recurring: bool, due: Option<f64>) {
        let due = due.map(time).filter(|_| !recurring);
        self.jobs.insert(id.to_owned(), due);
    }

    fn scheduled(&self) -> Scheduled {
        if self.jobs.values().any(Option::is_none) {
            return Scheduled::Repeating;
        }
        let last = self.jobs.values().flatten().chain(&self.wakeup).max();
        last.map_or(Scheduled::Nothing, |last| Scheduled::Until(*last))
    }
}

fn time(milliseconds: f64) -> SystemTime {
    UNIX_EPOCH + Duration::try_from_secs_f64(milliseconds / 1000.).unwrap_or_default()
}
