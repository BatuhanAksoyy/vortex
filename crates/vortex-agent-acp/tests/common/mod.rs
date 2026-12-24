//! What the replay tests share: a captured session played to the translator,
//! checking each message it sends against the recording.

use std::collections::VecDeque;

use serde_json::Value;
use vortex_agent::{
    AgentEvent, Decision, Message, PermissionMode, RuleScope, SessionCommand, ToolServer,
};
use vortex_agent_acp::{Agent, Start, Step, Translator};

pub fn replay_as(agent: Agent, fixture: &str) -> Vec<AgentEvent> {
    let records: Vec<Value> = fixture
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let mut translator = Translator::new(start(agent, &records));
    let mut out = VecDeque::from([translator.begin()]);
    let mut events = Vec::new();
    for record in records {
        let msg = &record["msg"];
        match record["dir"].as_str().unwrap() {
            "in" => check_sent(msg, &mut translator, &mut events, &mut out),
            "out" => collect(translator.on_line(&msg.to_string()), &mut events, &mut out),
            "note" => {}
            dir => panic!("unknown direction {dir}"),
        }
    }
    assert!(out.is_empty());
    events
}

fn check_sent(
    msg: &Value,
    translator: &mut Translator,
    events: &mut Vec<AgentEvent>,
    out: &mut VecDeque<Value>,
) {
    if out.is_empty() {
        collect(translator.on_command(command(msg)), events, out);
    }
    let mut sent = out.pop_front().unwrap();
    if msg["method"] == "initialize" {
        sent["params"]["clientInfo"]["version"] = msg["params"]["clientInfo"]["version"].clone();
        // The older recordings were made by a Vortex that could do less.
        sent["params"]["clientCapabilities"] = msg["params"]["clientCapabilities"].clone();
    }
    assert_eq!(&sent, msg);
}

fn start(agent: Agent, records: &[Value]) -> Start {
    let resume = records
        .iter()
        .find_map(|record| record["msg"]["first_session"].as_str());
    let mcp = records
        .iter()
        .find_map(|record| record["msg"]["params"]["mcpServers"].as_array()?.first());
    let tools = mcp.map(|server| ToolServer {
        name: server["name"].as_str().unwrap().into(),
        command: server["command"].as_str().unwrap().into(),
        args: server["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|arg| arg.as_str().unwrap().to_owned())
            .collect(),
        env: Vec::new(),
        commits: false,
        commit_directives: Vec::new(),
        tools: Vec::new(),
        asking: Vec::new(),
    });
    Start {
        agent,
        cwd: "/work".into(),
        resume: resume.map(str::to_owned),
        tools,
        ..Start::default()
    }
}

fn collect(step: Step, events: &mut Vec<AgentEvent>, out: &mut VecDeque<Value>) {
    assert_eq!(step.exit, None);
    events.extend(step.events);
    out.extend(step.out);
}

fn command(message: &Value) -> SessionCommand {
    let params = &message["params"];
    match message["method"].as_str() {
        Some("session/set_config_option") => config_command(params),
        Some("session/prompt" | "_session/steering") => prompt_command(message),
        Some("session/cancel") => SessionCommand::Interrupt,
        None => SessionCommand::Permission {
            request_id: message["id"].to_string(),
            decision: decision(&message["result"]),
        },
        method => panic!("unexpected client message: {method:?}"),
    }
}

fn decision(result: &Value) -> Decision {
    match result["outcome"]["optionId"].as_str() {
        Some("once" | "allow") => Decision::Allow,
        Some("always") => Decision::AllowAlways(RuleScope::Project),
        // The two questions of the recorded form, as the card answers them.
        _ if result["action"] == "accept" => {
            Decision::Answer(vec!["DuckDB".into(), "API, UI".into()])
        }
        _ => Decision::Deny { feedback: None },
    }
}

fn config_command(params: &Value) -> SessionCommand {
    match params["configId"].as_str() {
        Some("model") => SessionCommand::SetModel(params["value"].as_str().unwrap().into()),
        Some("effort" | "thought_level") => {
            SessionCommand::SetEffort(serde_json::from_value(params["value"].clone()).unwrap())
        }
        Some("mode") => SessionCommand::SetMode(match params["value"].as_str() {
            Some("accept-edits") => PermissionMode::EditAutomatically,
            Some("auto") => PermissionMode::Auto,
            _ => PermissionMode::Plan,
        }),
        other => panic!("unexpected configuration option: {other:?}"),
    }
}

fn prompt_command(message: &Value) -> SessionCommand {
    let text = message["params"]["prompt"][0]["text"].as_str().unwrap();
    let prompt = Message {
        text: text.into(),
        ..Message::default()
    };
    if message["method"] == "_session/steering" {
        SessionCommand::Steer(prompt)
    } else {
        SessionCommand::Send(prompt)
    }
}

pub fn reply(events: &[AgentEvent]) -> String {
    events
        .iter()
        .filter_map(|event| match event {
            AgentEvent::TextDelta { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}
