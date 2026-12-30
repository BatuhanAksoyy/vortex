//! Ending a session: its process gets the time to end what it runs in the
//! background, which would else go on with no one to end it.

#[cfg(unix)]
#[cfg(test)]
mod leaving {
    use std::{os::unix::fs::PermissionsExt as _, time::Duration};

    use vortex_agent::{AgentBackend as _, SessionSpec};
    use vortex_agent_claude::ClaudeBackend;

    /// Tidies up when it is asked to end, as the CLI does.
    const CLI: &str = "#!/bin/sh\ntrap 'touch tidied; exit 143' TERM\n\
                       touch started\nwhile :; do sleep 0.05; done\n";

    #[test]
    fn the_cli_is_asked_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("claude");
        std::fs::write(&program, CLI).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let session = ClaudeBackend::new(program)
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
        let driver = session.driver;
        let driver = std::thread::spawn(move || futures::executor::block_on(driver));
        while !dir.path().join("started").exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(session.commands);
        driver.join().unwrap();
        assert!(dir.path().join("tidied").exists());
    }
}
