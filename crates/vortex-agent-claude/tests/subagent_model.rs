//! The model chosen for subagents goes to the CLI with each session started.

#[cfg(unix)]
#[cfg(test)]
mod subagent_model {
    use std::{cell::RefCell, os::unix::fs::PermissionsExt as _, rc::Rc};

    use vortex_agent::{AgentBackend as _, SessionSpec};
    use vortex_agent_claude::ClaudeBackend;

    /// What the CLI finds in its environment.
    fn told(model: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("claude");
        let said = dir.path().join("said");
        let script = format!(
            "#!/bin/sh\necho \"$CLAUDE_CODE_SUBAGENT_MODEL,$CLAUDE_CODE_SUBAGENT_MODEL_FORCE\" > '{}'\n",
            said.display()
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let session = ClaudeBackend::new(program)
            .with_subagent_model(Rc::new(RefCell::new(model.to_owned())))
            .spawn(SessionSpec {
                boosts: vortex_agent::Boosts::default(),
                cwd: dir.path().to_owned(),
                env: Vec::new(),
                model: None,
                mode: None,
                effort: None,
                resume: None,
                fork: false,
                tools: None,
                handoff: None,
            })
            .unwrap();
        futures::executor::block_on(session.driver);
        std::fs::read_to_string(said).unwrap()
    }

    #[test]
    fn it_is_for_every_subagent_once_chosen() {
        assert_eq!(told("haiku").trim(), "haiku,1");
        assert_eq!(told("").trim(), ",");
    }
}
