//! What a phone is told of a chat's processes: the CPU and memory of its
//! agent, as the desktop's button says them but in coarse steps.

use gpui_kit::App;
use vortex_services::ProcessInfo;

use super::{
    ProcessMeter,
    detail::program,
    rows::{self, cpu, memory},
};
use crate::chat_view::remote_meters::RemoteMeter;

/// A reading changes with every poll; a phone is billed for each message, so
/// only a change worth a glance is told.
const CPU_STEP: f32 = 5.;
const MEMORY_STEP: u64 = 25 * 1024 * 1024;
/// Processes a page holds.
const PAGE_PROCESSES: usize = 200;

impl ProcessMeter {
    /// The processes in scope as a phone is told of them; `None` before the
    /// first reading or with nothing running.
    pub(crate) fn remote_meter(&self, cx: &App) -> Option<RemoteMeter> {
        let processes = self.processes.read(cx);
        let agents = self.scope.agents(processes, cx)?;
        let rows = rows::rows(&agents, "", rows::Order::default());
        let (cpu_total, memory_total) = rows::totals(&rows);
        (!rows.is_empty()).then(|| meter(cpu_total, memory_total, rows.len()))
    }

    /// Every process in scope with what the desktop's page shows of it,
    /// for a phone's page, and how many were left out; `None` before the
    /// first reading.
    pub fn remote_page(&self, cx: &App) -> Option<(Vec<RemoteProcess>, usize)> {
        let processes = self.processes.read(cx);
        let agents = self.scope.agents(processes, cx)?;
        let rows = rows::rows(&agents, "", rows::Order::default());
        let now = std::time::SystemTime::now();
        let listed = rows
            .iter()
            .take(PAGE_PROCESSES)
            .map(|row| remote_process(row.process, now))
            .collect();
        Some((listed, rows.len().saturating_sub(PAGE_PROCESSES)))
    }
}

/// A process as a phone's page shows it, its figures ready to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteProcess {
    pub pid: u32,
    pub depth: usize,
    pub name: String,
    pub command: String,
    pub cpu: String,
    pub memory: String,
    pub up: String,
    pub cwd: Option<String>,
}

fn remote_process(process: &ProcessInfo, now: std::time::SystemTime) -> RemoteProcess {
    RemoteProcess {
        pid: process.pid,
        depth: process.depth,
        name: program(&process.command, process.exe.as_deref()),
        command: process.command.clone(),
        cpu: cpu(process.cpu),
        memory: memory(process.memory),
        up: now
            .duration_since(process.started_at)
            .map_or_else(|_| String::new(), rows::duration),
        cwd: process.cwd.as_ref().map(|cwd| cwd.display().to_string()),
    }
}

fn step_cpu(percent: f32) -> f32 {
    (percent / CPU_STEP).round() * CPU_STEP
}

fn step_memory(bytes: u64) -> u64 {
    (bytes + MEMORY_STEP / 2) / MEMORY_STEP * MEMORY_STEP
}

/// The totals alone: the phone asks for the processes themselves when it
/// shows them, as a resend of each is billed.
fn meter(cpu_total: f32, memory_total: u64, count: usize) -> RemoteMeter {
    let notes = vec![format!(
        "{count} {}",
        if count == 1 { "process" } else { "processes" }
    )];
    RemoteMeter {
        name: "Resources".to_owned(),
        value: format!(
            "{} CPU, {}",
            cpu(step_cpu(cpu_total)),
            memory(step_memory(memory_total))
        ),
        notes,
        ..RemoteMeter::default()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use vortex_services::ProcessInfo;

    use super::{meter, remote_process};

    #[test]
    fn a_reading_is_given_in_steps_so_small_changes_say_nothing_new() {
        let first = meter(11.2, 340 * 1024 * 1024, 3);
        let later = meter(12.4, 342 * 1024 * 1024, 3);
        assert_eq!(first, later);
        assert_eq!(first.value, "10% CPU, 350.0 MB");
        assert_eq!(first.notes, ["3 processes"]);
        assert_ne!(first, meter(18.0, 340 * 1024 * 1024, 3));
    }

    #[test]
    fn a_process_is_given_whole_with_its_program_named() {
        let process = ProcessInfo {
            pid: 42,
            depth: 1,
            command: "/usr/bin/cargo test --quiet".to_owned(),
            cpu: 11.2,
            memory: 340 * 1024 * 1024,
            parent: None,
            status: "Run".to_owned(),
            started_at: SystemTime::UNIX_EPOCH,
            cwd: Some("/work".into()),
            exe: None,
        };
        let row = remote_process(&process, SystemTime::UNIX_EPOCH + Duration::from_secs(90));
        assert_eq!(row.name, "cargo");
        assert_eq!(row.command, "/usr/bin/cargo test --quiet");
        assert_eq!((row.cpu.as_str(), row.memory.as_str()), ("11%", "340.0 MB"));
        assert_eq!(row.cwd.as_deref(), Some("/work"));
        assert_eq!(row.up, "1m 30s");
    }

    #[test]
    fn one_process_is_not_plural() {
        assert_eq!(meter(0., 0, 1).notes, ["1 process"]);
    }
}
