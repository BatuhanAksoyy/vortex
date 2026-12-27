//! Replays a turn whose model writes its steps down with Codex's plan tool
//! and ticks them off.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod steps {
    use vortex_agent::{AgentEvent, StepState};

    use super::common::{text, translate};

    #[test]
    fn the_steps_come_as_a_list_each_time_one_changes() {
        let events = translate("todo");
        assert_eq!(text(&events), "Both are done.");
        let lists: Vec<Vec<(String, StepState)>> = events
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::Steps(steps) => Some(steps),
                _ => None,
            })
            .map(|steps| steps.into_iter().map(|it| (it.text, it.state)).collect())
            .collect();
        let list = |first, second| {
            vec![
                ("Add queue.js".to_owned(), first),
                ("Flush it when online".to_owned(), second),
            ]
        };
        let (pending, running, done) = (StepState::Pending, StepState::Running, StepState::Done);
        assert_eq!(
            lists,
            [
                list(running, pending),
                list(done, running),
                list(done, done)
            ]
        );
    }
}
