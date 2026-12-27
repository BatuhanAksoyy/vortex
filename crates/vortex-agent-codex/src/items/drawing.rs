//! A picture the model drew, as a call of its own that ends with the picture.

use base64::Engine as _;
use serde_json::{Value, json};
use vortex_agent::{AgentEvent, Picture};

use crate::protocol::{ImageGenerationFailure, ThreadItemImageGeneration};

/// The name its row shows.
pub const TOOL: &str = "Draw";

/// What was asked for, and the file Codex keeps the picture in, which it
/// tells only as the drawing ends.
pub fn input(drawing: &ThreadItemImageGeneration) -> Value {
    json!({ "file_path": drawing.saved_path, "prompt": drawing.revised_prompt })
}

pub fn result(drawing: &ThreadItemImageGeneration) -> AgentEvent {
    let picture = drawing.result.as_deref().and_then(picture);
    let said = match (&picture, &drawing.failure) {
        (Some(_), _) => drawing.revised_prompt.clone().unwrap_or_default(),
        (None, Some(ImageGenerationFailure::UsageLimitExceeded(_))) => {
            "Not drawn: the usage limit for pictures is reached.".to_owned()
        }
        (None, _) => "The picture could not be drawn.".to_owned(),
    };
    AgentEvent::ToolResult {
        id: drawing.id.clone(),
        output: said,
        is_error: picture.is_none(),
        pictures: picture.into_iter().collect(),
        patch: Vec::new(),
    }
}

fn picture(encoded: &str) -> Option<Picture> {
    let engine = base64::engine::general_purpose::STANDARD;
    let data = engine.decode(encoded).ok()?;
    Some(Picture {
        media_type: super::media_type(&data)?.to_owned(),
        data: data.into(),
    })
}
