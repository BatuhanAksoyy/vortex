//! Replays turns whose model writes its steps down and ticks them off, with
//! the task tools and with `TodoWrite`: the chat is told the list, and
//! none of the calls.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod steps {
    use vortex_agent::{AgentEvent, StepState};
    use vortex_agent_claude::Translator;

    use super::common::output_lines;

    /// Each list as the marks of its steps, with the first one's text.
    fn lists(name: &str) -> Vec<(String, String)> {
        let mut translator = Translator::default();
        let lines = output_lines(name);
        let events = lines.iter().flat_map(|line| translator.on_line(line));
        let mut lists = Vec::new();
        for event in events {
            match event {
                AgentEvent::Steps(steps) => {
                    let marks = steps.iter().map(|step| match step.state {
                        StepState::Pending => '.',
                        StepState::Running => '>',
                        StepState::Done => 'x',
                    });
                    lists.push((marks.collect(), steps[0].text.clone()));
                }
                AgentEvent::ToolCall(_) | AgentEvent::ToolResult { .. } => {
                    panic!("shows as a row: {event:?}")
                }
                _ => {}
            }
        }
        lists
    }

    #[test]
    fn tasks_are_added_ticked_off_and_dropped_one_by_one() {
        let lists = lists("tasks");
        let marks: Vec<&str> = lists.iter().map(|(marks, _)| marks.as_str()).collect();
        assert_eq!(marks, [".", "..", "...", ">..", ">>.", "x>.", "x>"]);
        assert!(lists.iter().all(|(_, first)| first == "Add queue.js"));
    }

    #[test]
    fn todos_come_whole() {
        let first = "Add queue.js".to_owned();
        let list = |marks: &str| (marks.to_owned(), first.clone());
        assert_eq!(lists("todos"), [list(">."), list("x>"), list("xx")]);
    }
}
