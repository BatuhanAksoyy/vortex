//! Project file model: gitignore-aware listing, tree building, language
//! detection, fuzzy path search, finding text and changing files. No UI dependencies.

mod files;
mod fuzzy;
mod indent;
mod language;
mod lines;
mod operations;
mod search;
mod tree;

pub use files::{FileList, ListOptions, list_files, list_folder};
pub use fuzzy::{PathMatch, fuzzy_match};
pub use indent::{Indent, indent_for};
pub use language::{CommentMarks, comment_marks, language_for_path};
pub use lines::{
    Edit, LineChange, change_lines, line_home, next_same, surround, whole_lines, word_at,
};
pub use operations::{create_file, create_folder, duplicate, move_into, rename, trash};
pub use search::{Finder, Found, Hit, MAX_HITS, Query, Replaced, replace, search, undo};
pub use tree::{TreeNode, build_tree};
