//! A form the agent asks the user to fill in (`elicitation/create`), as the
//! questions of the card Claude's questions have.

use serde_json::{Map, Value, json};
use vortex_agent::{Decision, PermissionRequest, Question, QuestionOption};

use crate::content::array;

/// The name Claude's tool has, by which the chat knows a call for questions.
const TOOL: &str = "AskUserQuestion";
/// Ends the name of the field for an answer in the user's own words.
const OWN_WORDS: &str = "_custom";

/// One question of a form, to give its answer back as the form wants it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    name: String,
    kind: Kind,
    /// The labels of the options, each with the value it stands for.
    options: Vec<(String, String)>,
    /// The form takes an answer in the user's own words apart.
    own_words: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Several,
    Number,
    Whole,
    YesNo,
}

/// The card for the form in `params`, and what its answers go into; `None`
/// for one that asks nothing Vortex can show.
#[must_use]
pub fn ask(id: &Value, params: &Value) -> Option<(PermissionRequest, Vec<Field>)> {
    let properties = params["requestedSchema"]["properties"].as_object()?;
    let asked = properties.iter().filter(|(name, _)| {
        let base = name.strip_suffix(OWN_WORDS);
        base.is_none_or(|base| !properties.contains_key(base))
    });
    let (questions, fields): (Vec<_>, Vec<_>) = asked
        .map(|(name, schema)| {
            let own_words = properties.contains_key(&format!("{name}{OWN_WORDS}"));
            question(name, schema, own_words)
        })
        .unzip();
    if questions.is_empty() {
        return None;
    }
    let told: Vec<Value> = (questions.iter())
        .map(|asked: &Question| json!({ "question": asked.text, "header": asked.header }))
        .collect();
    let request = PermissionRequest {
        id: id.to_string(),
        tool: TOOL.to_owned(),
        input: json!({ "questions": told }),
        description: params["message"].as_str().map(str::to_owned),
        remember: None,
        questions,
        subagent: None,
    };
    Some((request, fields))
}

fn question(name: &str, schema: &Value, own_words: bool) -> (Question, Field) {
    let text = |key: &str| schema[key].as_str().unwrap_or_default().to_owned();
    let kind = match schema["type"].as_str() {
        Some("array") => Kind::Several,
        Some("number") => Kind::Number,
        Some("integer") => Kind::Whole,
        Some("boolean") => Kind::YesNo,
        _ => Kind::Text,
    };
    let offered = match kind {
        Kind::Several => array(&schema["items"]["anyOf"]),
        Kind::YesNo => &[],
        _ => array(&schema["oneOf"]),
    };
    let mut options: Vec<QuestionOption> = offered.iter().map(option).collect();
    let mut values: Vec<(String, String)> = offered
        .iter()
        .zip(&options)
        .filter_map(|(offer, option)| {
            Some((option.label.clone(), offer["const"].as_str()?.to_owned()))
        })
        .collect();
    if kind == Kind::YesNo {
        for (label, value) in [("Yes", "true"), ("No", "false")] {
            options.push(QuestionOption {
                label: label.to_owned(),
                description: String::new(),
            });
            values.push((label.to_owned(), value.to_owned()));
        }
    }
    let (title, description) = (text("title"), text("description"));
    let question = Question {
        text: if description.is_empty() {
            title.clone()
        } else {
            description
        },
        header: title,
        options,
        multi_select: kind == Kind::Several,
    };
    let field = Field {
        name: name.to_owned(),
        kind,
        options: values,
        own_words,
    };
    (question, field)
}

fn option(offer: &Value) -> QuestionOption {
    let label = offer["title"].as_str().or_else(|| offer["const"].as_str());
    QuestionOption {
        label: label.unwrap_or_default().to_owned(),
        description: offer["description"].as_str().unwrap_or_default().to_owned(),
    }
}

/// The form's answer for the user's `decision`.
#[must_use]
pub fn answer(fields: &[Field], decision: &Decision) -> Value {
    let Decision::Answer(answers) = decision else {
        return json!({ "action": "decline" });
    };
    let mut content = Map::new();
    for (field, answer) in fields.iter().zip(answers) {
        field.fill(answer, &mut content);
    }
    json!({ "action": "accept", "content": content })
}

impl Field {
    /// Puts `answer`, as the card gives it, into the form's `content`.
    fn fill(&self, answer: &str, content: &mut Map<String, Value>) {
        if answer.is_empty() {
            return;
        }
        if self.kind == Kind::Several {
            let (chosen, own) = self.chosen(answer);
            content.insert(self.name.clone(), chosen.into());
            if !own.is_empty() && self.own_words {
                content.insert(format!("{}{OWN_WORDS}", self.name), own.into());
            }
            return;
        }
        match self.value(answer) {
            Some(value) => content.insert(self.name.clone(), self.typed(value)),
            None if self.own_words => {
                content.insert(format!("{}{OWN_WORDS}", self.name), answer.into())
            }
            None => content.insert(self.name.clone(), self.typed(answer)),
        };
    }

    fn value(&self, label: &str) -> Option<&str> {
        let option = self.options.iter().find(|(name, _)| name == label)?;
        Some(&option.1)
    }

    /// The options in `answer`, a list joined with ", ", and what is in it
    /// beyond them.
    fn chosen(&self, answer: &str) -> (Vec<String>, String) {
        let mut rest = answer;
        let mut chosen = Vec::new();
        while let Some((value, after)) = self.options.iter().find_map(|(label, value)| {
            let after = rest.strip_prefix(label.as_str())?;
            let after = after.strip_prefix(", ").or(after.is_empty().then_some(""));
            Some((value.clone(), after?))
        }) {
            chosen.push(value);
            rest = after;
        }
        (chosen, rest.to_owned())
    }

    fn typed(&self, answer: &str) -> Value {
        let number = || answer.trim().parse::<f64>().ok().map(Value::from);
        let whole = || answer.trim().parse::<i64>().ok().map(Value::from);
        let typed = match self.kind {
            Kind::Number => number(),
            Kind::Whole => whole(),
            Kind::YesNo => Some((answer == "true").into()),
            Kind::Text | Kind::Several => None,
        };
        typed.unwrap_or_else(|| answer.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form() -> Value {
        json!({ "requestedSchema": { "properties": {
            "q0": { "type": "string", "title": "Database", "description": "Which database?",
                "oneOf": [{ "const": "sqlite", "title": "SQLite", "description": "One file" }] },
            "q0_custom": { "type": "string", "title": "Database (other)" },
            "q1": { "type": "array", "title": "Parts", "description": "Which parts?",
                "items": { "anyOf": [{ "const": "api", "title": "API, REST" }, { "const": "ui", "title": "UI" }] } },
            "q1_custom": { "type": "string", "title": "Parts (other)" },
            "port": { "type": "integer", "title": "Port" },
            "tls": { "type": "boolean", "title": "Use TLS?" },
        } } })
    }

    #[test]
    fn a_forms_fields_are_questions_and_its_own_words_part_of_theirs() {
        let (request, _) = ask(&json!(3), &form()).unwrap();
        let texts: Vec<_> = request
            .questions
            .iter()
            .map(|it| it.text.as_str())
            .collect();
        assert_eq!(
            texts,
            ["Which database?", "Which parts?", "Port", "Use TLS?"]
        );
        assert!(request.questions[1].multi_select);
        assert_eq!(request.questions[3].options[0].label, "Yes");
        assert_eq!(ask(&json!(3), &json!({})), None);
    }

    #[test]
    fn answers_go_into_the_form_as_it_wants_them() {
        let (_, fields) = ask(&json!(3), &form()).unwrap();
        let answered = |answers: [&str; 4]| {
            let answers = answers.map(str::to_owned).to_vec();
            answer(&fields, &Decision::Answer(answers))["content"].clone()
        };
        assert_eq!(
            answered(["SQLite", "API, REST, UI, the docs", "8080", "Yes"]),
            json!({ "q0": "sqlite", "q1": ["api", "ui"], "q1_custom": "the docs", "port": 8080, "tls": true })
        );
        assert_eq!(
            answered(["DuckDB", "UI", "", "No"]),
            json!({ "q0_custom": "DuckDB", "q1": ["ui"], "tls": false })
        );
        let refused = answer(&fields, &Decision::Deny { feedback: None });
        assert_eq!(refused["action"], "decline");
    }
}
