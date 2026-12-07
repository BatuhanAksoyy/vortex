//! What a phone is told of a chat's processes: the CPU and memory of its
//! agent, as the desktop's button says them but in coarse steps.

use std::fmt::Write as _;

use gpui_kit::App;
use vortex_services::ProcessInfo;

use super::{
    ProcessMeter,
    rows::{self, cpu, memory},
};
use crate::chat_view::remote_meters::RemoteMeter;

/// A reading changes with every poll; a phone is billed for each message, so
/// only a change worth a glance is told.
const CPU_STEP: f32 = 5.;
const MEMORY_STEP: u64 = 25 * 1024 * 1024;
/// Processes listed one by one, and how much of a command line is told.
const LISTED: usize = 20;
const COMMAND: usize = 80;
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
        let listed: Vec<String> = rows
            .iter()
            .take(LISTED)
            .map(|row| line(row.process))
            .collect();
        (!rows.is_empty()).then(|| meter(cpu_total, memory_total, rows.len(), listed))
    }

    /// Every process in scope with what the desktop's page shows of it, as
    /// text for a phone's page; `None` before the first reading.
    pub fn remote_page(&self, cx: &App) -> Option<String> {
        let processes = self.processes.read(cx);
        let agents = self.scope.agents(processes, cx)?;
        let rows = rows::rows(&agents, "", rows::Order::default());
        let now = std::time::SystemTime::now();
        let blocks: Vec<String> = rows
            .iter()
            .take(PAGE_PROCESSES)
            .map(|row| block(row.process, now))
            .collect();
        let hidden = rows.len().saturating_sub(PAGE_PROCESSES);
        let more = if hidden > 0 {
            format!("\n\nand {hidden} more")
        } else {
            String::new()
        };
        Some(format!("{}{more}", blocks.join("\n\n")))
    }
}

/// One process whole: its figures, its command line and where it runs.
fn block(process: &ProcessInfo, now: std::time::SystemTime) -> String {
    let indent = "  ".repeat(process.depth);
    let up = now
        .duration_since(process.started_at)
        .map_or_else(|_| String::new(), rows::duration);
    let mut text = format!(
        "{indent}pid {}  {} CPU  {}  {}  up {up}\n{indent}{}",
        process.pid,
        cpu(process.cpu),
        memory(process.memory),
        process.status,
        process.command
    );
    if let Some(cwd) = &process.cwd {
        let _ = write!(text, "\n{indent}in {}", cwd.display());
    }
    text
}

fn step_cpu(percent: f32) -> f32 {
    (percent / CPU_STEP).round() * CPU_STEP
}

fn step_memory(bytes: u64) -> u64 {
    (bytes + MEMORY_STEP / 2) / MEMORY_STEP * MEMORY_STEP
}

/// One process: its command, indented under the one that started it, and
/// what it uses, in the same steps as the total.
fn line(process: &ProcessInfo) -> String {
    let command: String = process.command.chars().take(COMMAND).collect();
    let cut = if process.command.chars().count() > COMMAND {
        "…"
    } else {
        ""
    };
    let branch = if process.depth > 0 { "↳ " } else { "" };
    format!(
        "{branch}{command}{cut}  {} {}",
        cpu(step_cpu(process.cpu)),
        memory(step_memory(process.memory))
    )
}

fn meter(cpu_total: f32, memory_total: u64, count: usize, listed: Vec<String>) -> RemoteMeter {
    let mut notes = vec![format!(
        "{count} {}",
        if count == 1 { "process" } else { "processes" }
    )];
    notes.extend(listed);
    if count > LISTED {
        notes.push(format!("and {} more", count - LISTED));
    }
    RemoteMeter {
        name: "Resources".to_owned(),
        value: format!(
            "{} CPU, {}",
            cpu(step_cpu(cpu_total)),
            memory(step_memory(memory_total))
        ),
        percent: None,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use vortex_services::ProcessInfo;

    use super::{block, line, meter};

    fn process(depth: usize, command: &str) -> ProcessInfo {
        ProcessInfo {
            pid: 42,
            depth,
            command: command.to_owned(),
            cpu: 11.2,
            memory: 340 * 1024 * 1024,
            parent: None,
            status: String::new(),
            started_at: SystemTime::UNIX_EPOCH,
            cwd: None,
            exe: None,
        }
    }

    #[test]
    fn a_reading_is_given_in_steps_so_small_changes_say_nothing_new() {
        let first = meter(11.2, 340 * 1024 * 1024, 3, Vec::new());
        let later = meter(12.4, 342 * 1024 * 1024, 3, Vec::new());
        assert_eq!(first, later);
        assert_eq!(first.value, "10% CPU, 350.0 MB");
        assert_eq!(first.notes, ["3 processes"]);
        assert_ne!(first, meter(18.0, 340 * 1024 * 1024, 3, Vec::new()));
    }

    #[test]
    fn a_process_is_given_whole_under_its_parent() {
        let mut child = process(1, "cargo test --quiet");
        child.cwd = Some("/work".into());
        child.status = "Run".into();
        let text = block(&child, SystemTime::UNIX_EPOCH);
        assert_eq!(
            text,
            "  pid 42  11% CPU  340.0 MB  Run  up 0s\n  cargo test --quiet\n  in /work"
        );
    }

    #[test]
    fn one_process_is_not_plural() {
        assert_eq!(meter(0., 0, 1, Vec::new()).notes, ["1 process"]);
    }

    #[test]
    fn each_process_is_listed_under_its_parent_and_the_rest_counted() {
        assert_eq!(
            line(&process(1, "cargo test")),
            "↳ cargo test  10% 350.0 MB"
        );
        assert!(line(&process(0, &"x".repeat(200))).contains("…"));
        let listed = vec!["a".to_owned()];
        let notes = meter(0., 0, super::LISTED + 3, listed).notes;
        assert_eq!(notes.last().map(String::as_str), Some("and 3 more"));
    }
}
