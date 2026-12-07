//! What a phone is told of a chat's processes: the CPU and memory of its
//! agent, as the desktop's button says them but in coarse steps.

use gpui_kit::App;

use super::{
    ProcessMeter,
    rows::{self, cpu, memory},
};
use crate::chat_view::remote_meters::RemoteMeter;

/// A reading changes with every poll; a phone is billed for each message, so
/// only a change worth a glance is told.
const CPU_STEP: f32 = 5.;
const MEMORY_STEP: u64 = 25 * 1024 * 1024;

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
}

fn meter(cpu_total: f32, memory_total: u64, count: usize) -> RemoteMeter {
    let cpu_total = (cpu_total / CPU_STEP).round() * CPU_STEP;
    let memory_total = (memory_total + MEMORY_STEP / 2) / MEMORY_STEP * MEMORY_STEP;
    RemoteMeter {
        name: "Resources".to_owned(),
        value: format!("{} CPU, {}", cpu(cpu_total), memory(memory_total)),
        percent: None,
        notes: vec![format!(
            "{count} {}",
            if count == 1 { "process" } else { "processes" }
        )],
    }
}

#[cfg(test)]
mod tests {
    use super::meter;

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
    fn one_process_is_not_plural() {
        assert_eq!(meter(0., 0, 1).notes, ["1 process"]);
    }
}
