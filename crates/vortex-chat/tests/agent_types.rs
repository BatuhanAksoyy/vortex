//! The kinds of subagents: their page in the subagents view, picking a
//! model for one, and naming one in a message.

// Inside a `cfg(test)` module so helpers may `expect`, like unit tests.
#[cfg(test)]
mod common;

#[cfg(test)]
mod agent_types {
    use gpui_kit::TestAppContext;
    use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
    use vortex_agent::{AgentEvent, AgentType, ModelOption, SessionInfo, TypeSource};
    use vortex_chat::Status;

    use super::common::Harness;

    fn kind(name: &str, source: TypeSource) -> AgentType {
        AgentType {
            name: name.into(),
            description: format!("{name} for tests"),
            source,
            file: (source != TypeSource::Included).then(|| format!("/p/{name}.md").into()),
            ..AgentType::default()
        }
    }

    /// A chat whose project has the kind `reviewer`, with `Plan` included.
    fn chat(cx: &mut TestAppContext) -> Harness {
        let harness = Harness::new(cx);
        harness.script.borrow_mut().types.types = vec![kind("reviewer", TypeSource::Project)];
        let haiku = ModelOption {
            fast: false,
            id: "haiku".into(),
            resolved: "claude-haiku".into(),
            name: "Haiku".into(),
            description: String::new(),
            efforts: Vec::new(),
        };
        let told = ["reviewer", "Plan"].map(|name| kind(name, TypeSource::Included));
        harness.emit(
            cx,
            AgentEvent::Ready(SessionInfo {
                models: vec![haiku],
                agent_types: told.to_vec(),
                ..SessionInfo::default()
            }),
        );
        harness.commands();
        harness
    }

    fn click(harness: &Harness, cx: &mut TestAppContext, id: &'static str) {
        harness.with_window(cx, |window, cx| window.click(id, cx));
    }

    fn said(harness: &Harness, cx: &mut TestAppContext, label: &'static str) -> bool {
        harness.with_window(cx, |window, _| window.try_find_by_label(label).is_some())
    }

    #[gpui_kit::test]
    fn a_model_is_picked_for_ones_own_kind(cx: &mut TestAppContext) {
        let harness = chat(cx);
        click(&harness, cx, "chat-agents");
        assert!(said(&harness, cx, "reviewer: Same as the session"));
        assert!(said(&harness, cx, "Plan: Same as the session"));
        harness.with_window(cx, |window, _| {
            assert!(window.try_find("chat-agent-type-open-reviewer").is_some());
            assert!(window.try_find("chat-agent-type-open-Plan").is_none());
        });
        click(&harness, cx, "chat-agent-type-model-reviewer");
        for key in ["down", "down", "enter"] {
            harness.with_window(cx, |window, cx| window.press(key, cx));
        }
        assert!(said(&harness, cx, "reviewer: Haiku"));
        let own = &harness.script.borrow().types.types[0];
        assert_eq!(own.model.as_deref(), Some("haiku"));
    }

    #[gpui_kit::test]
    fn a_kind_is_named_in_a_message(cx: &mut TestAppContext) {
        let harness = chat(cx);
        click(&harness, cx, "chat-agents");
        click(&harness, cx, "chat-agent-type-use-Plan");
        harness.with_window(cx, |window, cx| window.input("the queue, then @rev", cx));
        assert!(said(&harness, cx, "agent-reviewer"));
        harness.with_window(cx, |window, cx| window.press("enter", cx));
        harness.type_and_send(cx, "it");
        let sent = harness.commands();
        let sent = format!("{sent:?}");
        assert!(
            sent.contains("@agent-Plan the queue, then @agent-reviewer it"),
            "{sent}"
        );
        assert_eq!(harness.status(cx), Status::Running);
    }
}
