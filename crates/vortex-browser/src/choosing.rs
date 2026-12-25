//! Fields that are not typed into: a drop-down list and a file field.

use std::path::PathBuf;

use anyhow::{Context as _, bail};
use serde_json::{Value, json};

use crate::Page;

/// Picks the option of a `<select>` whose label or value is given, as the
/// user would, and says which; or says why it cannot.
const CHOOSE: &str = "function (wanted) {
  if (!(this instanceof HTMLSelectElement)) {
    return { error: 'This is not a drop-down list.' };
  }
  const options = [...this.options];
  const label = (option) => option.label.trim();
  const found = options.find((option) => label(option) === wanted.trim())
    ?? options.find((option) => option.value === wanted);
  if (!found) {
    const all = options.slice(0, 50).map(label).join(', ');
    return { error: `The list has no such option. It has: ${all}` };
  }
  if (found.disabled) return { error: 'The option is disabled.' };
  this.focus();
  if (!this.multiple) this.selectedIndex = found.index;
  else found.selected = true;
  for (const name of ['input', 'change']) {
    this.dispatchEvent(new Event(name, { bubbles: true }));
  }
  return { chosen: label(found) };
}";

impl Page {
    /// Picks `option` of the list at `node`, by its label or value; the
    /// label of what was picked.
    ///
    /// # Errors
    /// When the element is no list, or has no such option.
    pub async fn choose_option(&self, node: i64, option: &str) -> anyhow::Result<String> {
        let resolve = json!({"backendNodeId": node});
        let resolved = self.call("DOM.resolveNode", resolve).await?;
        let choose = json!({
            "objectId": resolved["object"]["objectId"],
            "functionDeclaration": CHOOSE,
            "arguments": [{"value": option}],
            "returnByValue": true,
        });
        let done = self.call("Runtime.callFunctionOn", choose).await?;
        chosen(&done["result"]["value"])
    }

    /// Puts `files` in the file field at `node`.
    ///
    /// # Errors
    /// When the element takes no files.
    pub async fn set_files(&self, node: i64, files: &[PathBuf]) -> anyhow::Result<()> {
        let set = json!({"backendNodeId": node, "files": files});
        let set = self.call("DOM.setFileInputFiles", set).await;
        set.context("The element takes no files").map(drop)
    }
}

fn chosen(done: &Value) -> anyhow::Result<String> {
    if let Some(error) = done["error"].as_str() {
        bail!("{error}");
    }
    let chosen = done["chosen"].as_str();
    Ok(chosen.context("The page did not answer.")?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_that_cannot_be_made_says_why() {
        assert_eq!(chosen(&json!({"chosen": "Red"})).unwrap(), "Red");
        let refused = chosen(&json!({"error": "The option is disabled."})).unwrap_err();
        assert_eq!(refused.to_string(), "The option is disabled.");
        assert!(chosen(&Value::Null).is_err());
    }
}
