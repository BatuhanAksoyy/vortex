//! Stored threads searched and deleted, through the app-server that owns
//! them, as the fixture `stored` has it answer.

#[cfg(unix)]
#[cfg(test)]
mod stored {
    use std::{os::unix::fs::PermissionsExt as _, path::Path};

    use vortex_agent::{AgentBackend as _, Deletion};
    use vortex_agent_codex::CodexBackend;

    /// A Codex that answers from the fixture, however it is started.
    fn codex(dir: &Path) -> CodexBackend {
        let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/stored.jsonl");
        let program = dir.join("codex");
        let script = format!(
            "#!/bin/sh\nVORTEX_FAKE_CODEX_FIXTURE='{fixture}' exec '{}'\n",
            env!("CARGO_BIN_EXE_fake-codex")
        );
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        CodexBackend::new(program)
    }

    #[test]
    fn a_thread_is_found_by_what_was_said_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let codex = codex(dir.path());
        let search =
            |cwd| futures::executor::block_on(codex.search_sessions(Path::new(cwd), "LANTERN"));
        let found = search("/work").unwrap();
        let said: Vec<_> = found.iter().map(|found| found.snippet.as_str()).collect();
        assert_eq!(said, ["A lantern hangs over the door."]);
        assert_eq!(search("/elsewhere").unwrap(), []);
    }

    #[test]
    fn a_thread_is_deleted_for_good() {
        let dir = tempfile::tempdir().unwrap();
        let deletion = codex(dir.path()).delete_session(Path::new("/work"), "a-thread");
        let Some(Deletion::ForGood(deleted)) = deletion else {
            panic!("Codex deletes it itself");
        };
        futures::executor::block_on(deleted).unwrap();
    }
}
