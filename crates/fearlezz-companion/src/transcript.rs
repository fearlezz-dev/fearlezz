//! What the companion reads of an agent's transcript, the file a hook's `transcript_path` names:
//! only the agent's last chat message of the current turn, and a `STATUS:` line it wrote after a
//! given point. Nothing else of a transcript is read or kept.
//!
//! Claude Code writes one JSON line per content block (`{"type": "assistant", "message":
//! {"content": [{"type": "text", "text": ...}]}}`); Codex writes response items
//! (`{"type": "response_item", "payload": {"type": "message", "role": "assistant", "content":
//! [{"type": "output_text", "text": ...}]}}`). A person's prompt ends the search for a turn's
//! message.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::Path;

use serde_json::Value;

/// The most of a transcript's end read for the last message.
const TAIL: u64 = 2 * 1024 * 1024;

/// The longest a message the host takes is, in characters (the host's `LONGEST_MESSAGE`).
pub(crate) const LONGEST_MESSAGE: usize = 16 * 1024;

/// The longest a report the host takes is, in characters (the host's `LONGEST_WORDS`).
pub(crate) const LONGEST_WORDS: usize = 4096;

/// What a line of a transcript is, as far as these reads care.
enum Line {
    /// Text the agent wrote in chat.
    Said(String),
    /// A prompt of the person's.
    Prompt,
    /// Anything else: a tool call, its result, thinking, metadata.
    Other,
}

fn line(value: &Value) -> Line {
    let texts = |content: Option<&Value>, kind: &str| -> Option<String> {
        let blocks = content?.as_array()?;
        let text: Vec<&str> = blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some(kind))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect();
        (!text.is_empty()).then(|| text.join("\n"))
    };
    match value.get("type").and_then(Value::as_str) {
        Some("assistant") => {
            texts(value.pointer("/message/content"), "text").map_or(Line::Other, Line::Said)
        }
        Some("user") => match value.pointer("/message/content") {
            Some(Value::String(_)) => Line::Prompt,
            Some(Value::Array(blocks))
                if blocks
                    .iter()
                    .any(|b| b.get("type").and_then(Value::as_str) == Some("text")) =>
            {
                Line::Prompt
            }
            _ => Line::Other,
        },
        Some("response_item") => {
            let payload = value.get("payload");
            let role = payload.and_then(|p| p.get("role")).and_then(Value::as_str);
            match role {
                Some("assistant") => texts(payload.and_then(|p| p.get("content")), "output_text")
                    .map_or(Line::Other, Line::Said),
                Some("user") => Line::Prompt,
                _ => Line::Other,
            }
        }
        _ => Line::Other,
    }
}

/// The end of the transcript at `path` from `from` (or its last `TAIL` bytes), whole lines only.
fn read_from(path: &Path, from: Option<u64>) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = from.unwrap_or_else(|| len.saturating_sub(TAIL)).min(len);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::new();
    file.take(len - start).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // A tail cut into a line starts after its end.
    Some(if from.is_none() && start > 0 {
        text.split_once('\n')
            .map_or(String::new(), |(_, rest)| rest.to_owned())
    } else {
        text
    })
}

/// The agent's last chat message of the current turn in the transcript at `path`, cut to what
/// the host takes; None when it wrote none since the person's last prompt.
pub(crate) fn last_message(path: &Path) -> Option<String> {
    let text = read_from(path, None)?;
    for raw in text.lines().rev() {
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        match line(&value) {
            Line::Said(words) => return Some(cut(&words, LONGEST_MESSAGE)),
            Line::Prompt => return None,
            Line::Other => {}
        }
    }
    None
}

/// How long the transcript at `path` is now, to read what comes after.
pub(crate) fn len(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.len())
}

/// The first `STATUS:` line the agent wrote in the transcript at `path` after byte `from`.
pub(crate) fn status_after(path: &Path, from: u64) -> Option<String> {
    let text = read_from(path, Some(from))?;
    text.lines()
        .filter_map(|raw| serde_json::from_str::<Value>(raw).ok())
        .find_map(|value| match line(&value) {
            Line::Said(words) => status_line(&words),
            Line::Prompt | Line::Other => None,
        })
}

/// What follows `STATUS:` on the first line of `words` that starts with it, cut to what the
/// host takes.
pub(crate) fn status_line(words: &str) -> Option<String> {
    words.lines().find_map(|l| {
        let rest = l.trim_start().strip_prefix("STATUS:")?.trim();
        (!rest.is_empty()).then(|| cut(rest, LONGEST_WORDS))
    })
}

/// `words` cut to at most `most` characters.
pub(crate) fn cut(words: &str, most: usize) -> String {
    words.chars().take(most).collect()
}
