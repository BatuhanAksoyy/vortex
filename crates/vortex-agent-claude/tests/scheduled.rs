//! Replays a session whose model sets itself work for later: a job that
//! repeats, which it deletes again, one for the next minute and a wakeup.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod scheduled {
    use std::time::{Duration, UNIX_EPOCH};

    use vortex_agent::{AgentEvent, Scheduled};
    use vortex_agent_claude::Translator;

    use super::common::output_lines;

    #[test]
    fn what_is_still_to_come_is_told_as_it_changes() {
        let mut translator = Translator::default();
        let told: Vec<Scheduled> = output_lines("scheduled")
            .iter()
            .flat_map(|line| translator.on_line(line))
            .filter_map(|event| match event {
                AgentEvent::Scheduled(scheduled) => Some(scheduled),
                _ => None,
            })
            .collect();
        // The wakeup's, which is after the other job's.
        let last = UNIX_EPOCH + Duration::from_mins(29_977_286);
        assert_eq!(told, [Scheduled::Repeating, Scheduled::Until(last)]);
    }
}
