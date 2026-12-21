//! An ask's life on this machine: the tool calls a session is about to make, the asks it has
//! open, the decision a host answer or full send makes of one, and the answer the person gave
//! in the tool's own panel, read from the hook after it.
//!
//! A permission prompt's hook (`PermissionRequest`) names no tool call id, so it is matched to
//! the `PreToolUse` before it by session, tool and input; the tool call's id then finds the
//! ask again when the tool ran (`PostToolUse`). In the companion's state folder, below `asks/`:
//! - `<session>.calls.json`: the session's latest tool calls (`Call`), newest last.
//! - `<session>.json`: its open asks (`Open`), oldest first.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash as _, Hasher as _};
use std::io;
use std::path::{Path, PathBuf};

use fearlezz_track::{Answer, Choice, Question, SessionKey};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::journal;
use crate::transcript::{LONGEST_WORDS, cut};

const ASKS: &str = "asks";

/// The most tool calls and open asks kept per session.
const MOST: usize = 32;

/// The tool Claude Code asks the person its questions with.
pub(crate) const QUESTION_TOOL: &str = "AskUserQuestion";

/// What tells a tool call's input from another's: a hash of its JSON.
pub(crate) fn input_hash(input: &Value) -> u64 {
    let mut hasher = DefaultHasher::new();
    input.to_string().hash(&mut hasher);
    hasher.finish()
}

/// A tool call the session is about to make.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Call {
    tool: String,
    input: u64,
    id: String,
}

/// An ask the session has open: signal `n`, its tool call, and what it asks.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Open {
    /// The signal that asked.
    pub n: u64,
    /// The tool it asks about.
    pub tool: String,
    /// Its input's hash.
    pub input: u64,
    /// The tool call's id, when its `PreToolUse` was seen.
    #[serde(default)]
    pub id: Option<String>,
    /// For a question, the questions as the tool put them (its input's `questions`).
    #[serde(default)]
    pub questions: Option<Value>,
    /// Whether this machine decided it (a host answer, full send), so the tool's running says
    /// nothing of the person's choice in the panel.
    #[serde(default)]
    pub decided: bool,
}

fn file(state: &Path, session: &SessionKey, suffix: &str) -> io::Result<PathBuf> {
    Ok(state
        .join(ASKS)
        .join(format!("{}{suffix}", journal::count_name(session)?)))
}

fn read<T: DeserializeOwned>(path: &Path) -> Vec<T> {
    fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Changes the list of `suffix` of `session` with `f`, holding the journal's lock; what `f`
/// answers.
fn change<T, R>(
    state: &Path,
    session: &SessionKey,
    suffix: &str,
    f: impl FnOnce(&mut Vec<T>) -> R,
) -> io::Result<R>
where
    T: Serialize + DeserializeOwned,
{
    let path = file(state, session, suffix)?;
    journal::locked(state, || {
        fs::create_dir_all(state.join(ASKS))?;
        let mut items: Vec<T> = read(&path);
        let out = f(&mut items);
        if items.len() > MOST {
            items.drain(..items.len() - MOST);
        }
        if items.is_empty() {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        } else {
            journal::write_whole(&path, &serde_json::to_vec(&items)?)?;
        }
        Ok(out)
    })
}

/// Notes the tool call `id` of `session` about to run.
pub(crate) fn about_to_run(
    state: &Path,
    session: &SessionKey,
    tool: &str,
    input: &Value,
    id: &str,
) {
    let call = Call {
        tool: tool.to_owned(),
        input: input_hash(input),
        id: id.to_owned(),
    };
    drop(change(
        state,
        session,
        ".calls.json",
        |calls: &mut Vec<Call>| {
            calls.push(call);
        },
    ));
}

/// The id of the latest tool call of `session` with `tool` and `input`.
pub(crate) fn call_id(
    state: &Path,
    session: &SessionKey,
    tool: &str,
    input: &Value,
) -> Option<String> {
    let hash = input_hash(input);
    read::<Call>(&file(state, session, ".calls.json").ok()?)
        .into_iter()
        .rev()
        .find(|c| c.tool == tool && c.input == hash)
        .map(|c| c.id)
}

/// Keeps `open` among the open asks of `session`.
pub(crate) fn opened(state: &Path, session: &SessionKey, open: Open) {
    drop(change(state, session, ".json", |asks: &mut Vec<Open>| {
        asks.push(open);
    }));
}

/// The open ask of `session` about `tool` with `input` no one decided yet, the newest.
pub(crate) fn find(state: &Path, session: &SessionKey, tool: &str, input: &Value) -> Option<Open> {
    let hash = input_hash(input);
    read::<Open>(&file(state, session, ".json").ok()?)
        .into_iter()
        .rev()
        .find(|a| a.tool == tool && a.input == hash && !a.decided)
}

/// Notes that this machine decided ask `n` of `session`.
pub(crate) fn decided(state: &Path, session: &SessionKey, n: u64) {
    drop(change(state, session, ".json", |asks: &mut Vec<Open>| {
        for ask in asks.iter_mut().filter(|a| a.n == n) {
            ask.decided = true;
        }
    }));
}

/// Takes the open ask of `session` the tool call `id` made, if any.
pub(crate) fn take(state: &Path, session: &SessionKey, id: &str) -> Option<Open> {
    change(state, session, ".json", |asks: &mut Vec<Open>| {
        let at = asks.iter().position(|a| a.id.as_deref() == Some(id))?;
        Some(asks.remove(at))
    })
    .ok()
    .flatten()
}

/// Takes every open ask of `session`: its turn ended.
pub(crate) fn take_all(state: &Path, session: &SessionKey) -> Vec<Open> {
    change(state, session, ".json", std::mem::take).unwrap_or_default()
}

/// The questions of a question tool call's input.
fn questions(input: &Value) -> &[Value] {
    input
        .get("questions")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

/// A question's options' labels.
fn labels(question: &Value) -> Vec<&str> {
    question
        .get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|o| o.get("label").and_then(Value::as_str))
        .collect()
}

/// The option the agent recommends, by its label ending in "(Recommended)".
fn recommended(question: &Value) -> Option<usize> {
    labels(question)
        .iter()
        .position(|l| l.trim_end().to_lowercase().ends_with("(recommended)"))
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}

/// The ask a question tool call puts to the person: one question with its options and the one
/// recommended; several, as their words one per line, with no options.
pub(crate) fn question(input: &Value) -> Question {
    let asked = questions(input);
    if let [one] = asked {
        let options = one
            .get("options")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|o| {
                Some(Choice {
                    label: cut(text(o, "label")?, LONGEST_WORDS),
                    about: text(o, "description").map(|d| cut(d, LONGEST_WORDS)),
                })
            })
            .collect();
        return Question {
            words: cut(text(one, "question").unwrap_or_default(), LONGEST_WORDS),
            options,
            recommended: recommended(one).and_then(|i| u32::try_from(i).ok()),
        };
    }
    let words: Vec<&str> = asked.iter().filter_map(|q| text(q, "question")).collect();
    Question {
        words: cut(&words.join("\n"), LONGEST_WORDS),
        options: Vec::new(),
        recommended: None,
    }
}

/// What a permission prompt for `tool` with `input` shows the person: the tool and its command,
/// address or pattern, or a file's name, never its path.
pub(crate) fn permission(tool: &str, input: &Value) -> Question {
    let shown = ["command", "url", "pattern", "query"]
        .iter()
        .find_map(|k| text(input, k).map(str::to_owned))
        .or_else(|| {
            ["file_path", "notebook_path", "path"].iter().find_map(|k| {
                let path = Path::new(text(input, k)?);
                Some(path.file_name()?.to_string_lossy().into_owned())
            })
        });
    let words = match shown {
        Some(shown) => format!("{tool}: {shown}"),
        None => tool.to_owned(),
    };
    Question {
        words: cut(&words, LONGEST_WORDS),
        options: Vec::new(),
        recommended: None,
    }
}

/// What a permission prompt's hook decides.
pub(crate) enum Decision {
    /// Let the tool call run, with this input when it changes it (a question's answers).
    Allow(Option<Value>),
    /// Refuse it, saying why.
    Deny(String),
}

/// The input of question tool call `input` with `answers` for its questions, by their words.
fn answered(input: &Value, answers: Vec<(String, String)>) -> Value {
    let mut out = input.clone();
    let map: serde_json::Map<String, Value> = answers
        .into_iter()
        .map(|(q, a)| (q, Value::String(a)))
        .collect();
    if let Some(fields) = out.as_object_mut() {
        fields.insert("answers".to_owned(), Value::Object(map));
    }
    out
}

/// The decision the host's `answer` to `open` makes, for the tool call `input`; None for an
/// answer it cannot carry (one that answers only one of several questions).
pub(crate) fn from_answer(open: &Open, input: &Value, answer: &Answer) -> Option<Decision> {
    if open.tool != QUESTION_TOOL {
        return Some(match answer {
            Answer::No => Decision::Deny("The person declined this on the proof host.".into()),
            Answer::Yes | Answer::Option { .. } | Answer::Words { .. } => Decision::Allow(None),
        });
    }
    let [one] = questions(input) else {
        return None;
    };
    let words = text(one, "question")?.to_owned();
    let chosen = match answer {
        Answer::Option { index } => labels(one).get(usize::try_from(*index).ok()?)?.to_string(),
        Answer::Words { words } => words.clone(),
        Answer::Yes | Answer::No => return None,
    };
    Some(Decision::Allow(Some(answered(
        input,
        vec![(words, chosen)],
    ))))
}

/// The decision full send makes of a prompt for `tool` with `input`: a permission is allowed,
/// a question takes each question's recommended option; None when a question has none.
pub(crate) fn by_full_send(tool: &str, input: &Value) -> Option<Decision> {
    if tool != QUESTION_TOOL {
        return Some(Decision::Allow(None));
    }
    let asked = questions(input);
    if asked.is_empty() {
        return None;
    }
    let answers = asked
        .iter()
        .map(|q| {
            let words = text(q, "question")?.to_owned();
            let label = labels(q).get(recommended(q)?)?.to_string();
            Some((words, label))
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Decision::Allow(Some(answered(input, answers))))
}

/// What a permission prompt's hook prints for `decision`.
pub(crate) fn printed(decision: &Decision) -> String {
    let decision = match decision {
        Decision::Allow(None) => json!({"behavior": "allow"}),
        Decision::Allow(Some(input)) => json!({"behavior": "allow", "updatedInput": input}),
        Decision::Deny(message) => json!({"behavior": "deny", "message": message}),
    };
    json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}})
        .to_string()
}

/// The answer the person gave in the tool's panel to `open`, read from the tool's running: a
/// permission was allowed; a question's answer from what the tool returned (or its input).
pub(crate) fn seen_in_tool(open: &Open, payload: &Value) -> Option<Answer> {
    if open.tool != QUESTION_TOOL {
        return Some(Answer::Yes);
    }
    let given = payload
        .pointer("/tool_response/answers")
        .or_else(|| payload.pointer("/tool_input/answers"))
        .and_then(Value::as_object)?;
    let asked = open.questions.as_ref().map(questions).unwrap_or_default();
    if let [one] = asked {
        let chosen = given.get(text(one, "question")?)?.as_str()?;
        return Some(match labels(one).iter().position(|l| *l == chosen) {
            Some(i) => Answer::Option {
                index: u32::try_from(i).ok()?,
            },
            None => Answer::Words {
                words: cut(chosen, crate::transcript::LONGEST_MESSAGE),
            },
        });
    }
    let words: Vec<String> = given
        .iter()
        .filter_map(|(q, a)| Some(format!("{q}: {}", a.as_str()?)))
        .collect();
    (!words.is_empty()).then(|| Answer::Words {
        words: cut(&words.join("\n"), crate::transcript::LONGEST_MESSAGE),
    })
}
