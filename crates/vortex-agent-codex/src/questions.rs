//! Questions Codex asks with `item/tool/requestUserInput`, as the same card
//! and tool row Claude's have. Codex names no item for the call, so the row
//! is made here: what was asked and answered stays in the chat.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Decision, PermissionRequest, Question, QuestionOption, ToolCall};

use crate::{
    protocol::{
        ToolRequestUserInputAnswer, ToolRequestUserInputParams, ToolRequestUserInputQuestion,
        ToolRequestUserInputResponse,
    },
    rpc,
    translate::Step,
};

/// The name Claude's tool has, by which the chat knows a call for questions.
const TOOL: &str = "AskUserQuestion";

/// What was asked, until it is answered.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    call: String,
    questions: Vec<ToolRequestUserInputQuestion>,
}

/// The row and the card for `params`.
pub(crate) fn ask(params: ToolRequestUserInputParams) -> (ToolCall, PermissionRequest, Asked) {
    let input = json!({ "questions": params.questions });
    let call = ToolCall {
        id: params.item_id.clone(),
        parent: None,
        name: TOOL.to_owned(),
        input: input.clone(),
    };
    let card = PermissionRequest {
        id: String::new(),
        tool: TOOL.to_owned(),
        input,
        description: None,
        remember: None,
        questions: params.questions.iter().map(question).collect(),
        subagent: None,
    };
    let asked = Asked {
        call: params.item_id,
        questions: params.questions,
    };
    (call, card, asked)
}

fn question(asked: &ToolRequestUserInputQuestion) -> Question {
    let options = asked.options.iter().flatten();
    let options = options.map(|option| QuestionOption {
        label: option.label.clone(),
        description: option.description.clone(),
    });
    Question {
        text: asked.question.clone(),
        header: asked.header.clone(),
        options: options.collect(),
        multi_select: false,
    }
}

impl Asked {
    /// The response to request `id` with the user's `decision`. Codex takes
    /// answers alone, so a refusal is given as the answer.
    pub(crate) fn answered(self, id: Value, decision: &Decision) -> Step {
        let answers = match decision {
            Decision::Answer(answers) => answers.clone(),
            Decision::Deny { feedback } => {
                vec![feedback.clone().unwrap_or_default(); self.questions.len()]
            }
            Decision::Allow | Decision::AllowAlways(_) => Vec::new(),
        };
        let given = self.questions.iter().zip(answers);
        let (keyed, said): (BTreeMap<_, _>, Vec<_>) = given
            .map(|(question, answer)| {
                let shown = if question.is_secret == Some(true) {
                    "(not shown)"
                } else {
                    &answer
                };
                let said = format!("\"{}\"=\"{shown}\"", question.question);
                let answers = vec![answer];
                let answer = ToolRequestUserInputAnswer { answers };
                ((question.id.clone(), answer), said)
            })
            .unzip();
        let response = ToolRequestUserInputResponse { answers: keyed };
        // As Claude's CLI words it, which the chat reads the answers from.
        let output = format!("The user answered: {}. ", said.join(", "));
        Step {
            events: vec![AgentEvent::ToolResult {
                id: self.call,
                output,
                pictures: Vec::new(),
                is_error: false,
                patch: Vec::new(),
            }],
            out: vec![rpc::response(id, json!(response))],
            ..Step::default()
        }
    }
}
