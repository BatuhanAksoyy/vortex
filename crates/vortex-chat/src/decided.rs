//! The calls that ask the user to decide, questions and plans, as their rows
//! read afterwards. The CLI's results for them are written to the model.

use serde_json::Value;
use vortex_agent::ToolCall;

const APPROVED: &str = "User has approved your plan";

/// Each question of the call with the user's answer in the CLI's `output`,
/// `The user answered: "Which city?"="Istanbul", …`. `None` for another call
/// or an output that does not read so.
pub fn answers(call: &ToolCall, output: &str) -> Option<Vec<(String, String)>> {
    let mut rest = output;
    let questions = call.input.get("questions")?.as_array()?;
    let texts: Vec<&str> = questions
        .iter()
        .filter_map(|question| question.get("question")?.as_str())
        .collect();
    let mut answers = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        let (_, after) = rest.split_once(&format!("\"{text}\"=\""))?;
        // An answer in the user's own words may hold quotes, so it ends only
        // where the next question or the note after the last one starts.
        let end = texts.get(index + 1).map_or_else(
            || after.rfind("\". "),
            |next| after.find(&format!("\", \"{next}\"=\"")),
        )?;
        answers.push(((*text).to_owned(), after[..end].to_owned()));
        rest = &after[end..];
    }
    (!answers.is_empty()).then_some(answers)
}

/// The plan of a call that the user approved.
pub fn approved_plan<'a>(call: &'a ToolCall, output: &str) -> Option<&'a str> {
    let plan = plan(&call.input).filter(|_| call.name == "ExitPlanMode")?;
    output.starts_with(APPROVED).then_some(plan)
}

/// What the call is about, for its row's header: the questions' short
/// labels, or the plan's heading.
pub fn subject(input: &Value) -> Option<String> {
    if let Some(plan) = plan(input) {
        let heading = plan.lines().map(|line| line.trim_start_matches('#').trim());
        return heading
            .into_iter()
            .find(|line| !line.is_empty())
            .map(str::to_owned);
    }
    let questions = input.get("questions")?.as_array()?;
    let labels: Vec<&str> = questions
        .iter()
        .filter_map(|question| question.get("header")?.as_str())
        .collect();
    Some(labels.join(", "))
}

/// The CLI's `output` for `call` as the user would read it; `None` when it
/// already does.
pub fn readable(call: &ToolCall, output: &str) -> Option<String> {
    if approved_plan(call, output).is_some() {
        return Some("Approved".to_owned());
    }
    let answers = answers(call, output)?;
    let lines: Vec<String> = answers
        .into_iter()
        .map(|(question, answer)| format!("{question}\n{answer}"))
        .collect();
    Some(lines.join("\n\n"))
}

fn plan(input: &Value) -> Option<&str> {
    input.get("plan")?.as_str()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn call(name: &str, input: Value) -> ToolCall {
        ToolCall {
            id: "t".into(),
            parent: None,
            name: name.into(),
            input,
        }
    }

    fn asked() -> ToolCall {
        let question = |text: &str, header: &str| json!({ "question": text, "header": header });
        let questions = [
            question("Which fruits do you like?", "Fruits"),
            question("Which city do you prefer?", "City"),
        ];
        call("AskUserQuestion", json!({ "questions": questions }))
    }

    #[test]
    fn answers_are_read_from_what_the_cli_tells_the_model() {
        let output = "The user answered: \"Which fruits do you like?\"=\"Apple, Banana\", \
             \"Which city do you prefer?\"=\"the \"big\" one\". Read the answers carefully — \
             they may request clarification.";
        let answers = answers(&asked(), output).unwrap();
        assert_eq!(answers[0].1, "Apple, Banana");
        assert_eq!(answers[1].1, "the \"big\" one");
        assert_eq!(
            readable(&asked(), output).unwrap(),
            "Which fruits do you like?\nApple, Banana\n\nWhich city do you prefer?\nthe \"big\" one"
        );
        assert_eq!(subject(&asked().input).unwrap(), "Fruits, City");
        assert_eq!(readable(&asked(), "Something else"), None);
    }

    #[test]
    fn an_approved_plan_is_named_by_its_heading() {
        let plan = call(
            "ExitPlanMode",
            json!({ "plan": "\n# Add retries\n\n1. One" }),
        );
        let output = "User has approved your plan. You can now start coding.";
        assert_eq!(readable(&plan, output).unwrap(), "Approved");
        assert!(approved_plan(&plan, output).unwrap().contains("1. One"));
        assert_eq!(subject(&plan.input).unwrap(), "Add retries");
        assert_eq!(readable(&plan, "The user does not want this."), None);
    }
}
