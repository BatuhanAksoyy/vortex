#[cfg(test)]
mod sign_in {
    use std::path::PathBuf;

    use vortex_agent::{AgentBackend, Program};
    use vortex_agent_acp::{AcpBackend, Agent};

    fn command_for(path: &str) -> String {
        let program = Program::new("opencode", &[]);
        program.choose(Some(PathBuf::from(path)));
        AcpBackend::new(Agent::OpenCode, program)
            .sign_in_command()
            .unwrap()
    }

    /// `OpenCode` signs accounts in only at a terminal, so the command is
    /// typed into a shell: a path with a space or a quote must stay one word.
    #[test]
    fn the_sign_in_command_keeps_an_odd_path_whole() {
        if cfg!(windows) {
            assert_eq!(
                command_for("/opt/it's/opencode"),
                "& '/opt/it''s/opencode' auth login"
            );
            return;
        }
        assert_eq!(
            command_for("/opt/open code/opencode"),
            "'/opt/open code/opencode' auth login"
        );
        assert_eq!(
            command_for("/opt/it's/opencode"),
            r"'/opt/it'\''s/opencode' auth login"
        );
    }
}
