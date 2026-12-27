//! What holds for the captured sessions themselves: nothing of the machine
//! they were captured on is in them, and every line is one Vortex reads.

// Inside a `cfg(test)` module so helpers may `unwrap`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod fixtures {
    use vortex_agent_claude::Translator;

    use super::common::{fixture_path, output_lines};

    const FIXTURES: [&str; 24] = [
        "allow",
        "background",
        "edit",
        "deny",
        "interrupt",
        "controls",
        "plan",
        "usage",
        "fallback",
        "commands",
        "ask",
        "questions",
        "skills",
        "hooks",
        "resume",
        "followup",
        "models",
        "queued",
        "aside",
        "tasks",
        "todos",
        "mcp",
        "types",
        "refusal",
    ];

    #[test]
    fn fixtures_hold_no_personal_data() {
        for name in FIXTURES {
            let text = std::fs::read_to_string(fixture_path(name)).unwrap();
            for needle in ["/home/", "/Users/", "/tmp/", "@"] {
                assert!(!text.contains(needle), "{name} contains {needle:?}");
            }
        }
    }

    #[test]
    fn every_output_line_decodes() {
        for name in FIXTURES {
            for line in output_lines(name) {
                assert!(Translator::decode(&line).is_ok(), "{name}: {line}");
            }
        }
    }
}
