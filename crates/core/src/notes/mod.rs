//! Local library and opt-in Chaoxing notebook operations. No background sync.
mod cloud;
mod document;
mod library;
mod share;
pub(crate) use share::{NoteSelection, ShareSource};
#[cfg(test)]
mod tests;

use crate::common::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum NoteFormat {
    #[default]
    Markdown,
    Json,
}

fn validate_text(input: &str, limit: usize, multiline: bool) -> Result<()> {
    require(
        input.chars().count() <= limit
            && input == clean(input, limit)
            && !input
                .chars()
                .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\t'))),
        "BAD_NOTE_TEXT",
        "请检查文本长度、控制字符、带查询参数的链接和敏感字段。",
    )
}

fn heading(input: &str, max: usize) -> Result<()> {
    validate_text(input, max, false)?;
    require(
        !input.is_empty() && input.trim() == input,
        "BAD_TITLE",
        "请填写名称，首尾不要留空。",
    )
}

pub(crate) use document::demo_document;
