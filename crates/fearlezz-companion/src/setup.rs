//! `setup [--write]`: the hook entries that run the companion in each agent tool, printed, and
//! with `--write` merged into each tool's own settings, keeping every other entry.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::dirs;

/// An agent tool the companion hooks into.
struct Tool {
    /// Its name as people know it.
    name: &'static str,
    /// Its name in the hook command.
    agent: &'static str,
    /// The variable that moves its folder, and the folder below home otherwise.
    home_var: &'static str,
    folder: &'static str,
    /// The file of its global hooks, in its folder.
    file: &'static str,
    /// The hook events that say something about a session.
    events: &'static [&'static str],
}

const TOOLS: [Tool; 2] = [
    Tool {
        name: "Claude Code",
        agent: "claude-code",
        home_var: "CLAUDE_CONFIG_DIR",
        folder: ".claude",
        file: "settings.json",
        events: &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PostToolUseFailure",
            "PermissionRequest",
            "Notification",
            "Stop",
            "SubagentStart",
            "SubagentStop",
            "SessionEnd",
        ],
    },
    Tool {
        name: "Codex",
        agent: "codex",
        home_var: "CODEX_HOME",
        folder: ".codex",
        file: "hooks.json",
        events: &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PostToolUseFailure",
            "PermissionRequest",
            "Stop",
            "SubagentStart",
            "SubagentStop",
            "SessionEnd",
            "Interrupt",
        ],
    },
];

/// How long an agent tool lets the hook run, in seconds. It takes milliseconds.
const TIMEOUT: u64 = 5;

/// How long a permission prompt's hook may wait for the person's answer on the host, in
/// seconds: a day. The tool's own prompt answers it sooner, and ends the hook.
const ASK_TIMEOUT: u64 = 24 * 60 * 60;

/// How long the tool lets the hook of `event` run.
fn timeout(event: &str) -> u64 {
    if event == "PermissionRequest" {
        ASK_TIMEOUT
    } else {
        TIMEOUT
    }
}

impl Tool {
    fn command(&self) -> String {
        format!("fearlezz-companion hook {}", self.agent)
    }

    fn path(&self) -> Option<PathBuf> {
        let dir = std::env::var_os(self.home_var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| dirs::home().map(|h| h.join(self.folder)))?;
        Some(dir.join(self.file))
    }

    /// The tool's hook entries for the companion alone.
    fn entries(&self) -> Value {
        let mut hooks = Map::new();
        for event in self.events {
            hooks.insert((*event).to_owned(), json!([self.group(event)]));
        }
        json!({ "hooks": hooks })
    }

    fn group(&self, event: &str) -> Value {
        json!({ "hooks": [{ "type": "command", "command": self.command(), "timeout": timeout(event) }] })
    }
}

/// Prints the entries, and with `write` merges them into each tool's settings.
pub(crate) fn run(write: bool) -> Result<(), String> {
    let mut failed = Vec::new();
    for tool in &TOOLS {
        let path = tool.path();
        let shown = path.as_ref().map_or_else(
            || format!("~/{}/{}", tool.folder, tool.file),
            |p| p.display().to_string(),
        );
        if write {
            match path
                .as_deref()
                .ok_or("HOME is not set".to_owned())
                .and_then(|p| merge(tool, p))
            {
                Ok(0) => println!("{}: {shown} already runs the companion", tool.name),
                Ok(n) => println!(
                    "{}: added or updated {n} hook entries in {shown}",
                    tool.name
                ),
                Err(e) => {
                    println!("{}: left {shown} alone: {e}", tool.name);
                    failed.push(shown);
                }
            }
        } else {
            let entries = serde_json::to_string_pretty(&tool.entries()).unwrap_or_default();
            println!("{} ({shown}):\n{entries}\n", tool.name);
        }
    }
    println!(
        "Where agent settings are managed (by nix or home-manager, for example), add these entries there; --write leaves a linked file alone."
    );
    if !failed.is_empty() {
        return Err(format!(
            "could not write {}: add the entries `fearlezz-companion setup` prints by hand",
            failed.join(" and ")
        ));
    }
    if write {
        println!(
            "next: fearlezz setup login, if this machine is not signed in, so the companion can send"
        );
    } else {
        println!("next: fearlezz-companion setup --write");
    }
    Ok(())
}

/// Adds the companion's entries to the settings at `path` where they are missing, and gives an
/// entry of its own the timeout it needs; how many it added or changed. Every other key and
/// entry stays as it was.
fn merge(tool: &Tool, path: &Path) -> Result<usize, String> {
    if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err("it is a link, so something else manages it".into());
    }
    let mut settings: Value = match fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => json!({}),
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("it is not JSON: {e}"))?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e.to_string()),
    };
    let root = settings.as_object_mut().ok_or("it is not a JSON object")?;
    let hooks = root
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("its hooks are not a JSON object")?;
    let command = tool.command();
    let mut added = 0;
    for event in tool.events {
        let groups = hooks
            .entry((*event).to_owned())
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| format!("its {event} hooks are not a list"))?;
        let wanted = json!(timeout(event));
        let mut ours = false;
        for hook in groups
            .iter_mut()
            .filter_map(|g| g.get_mut("hooks").and_then(Value::as_array_mut))
            .flatten()
            .filter(|h| h.get("command").and_then(Value::as_str) == Some(&command))
        {
            ours = true;
            // An entry an older companion wrote gets the timeout this one needs.
            if hook.get("timeout") != Some(&wanted)
                && let Some(hook) = hook.as_object_mut()
            {
                hook.insert("timeout".to_owned(), wanted.clone());
                added += 1;
            }
        }
        if !ours {
            groups.push(tool.group(event));
            added += 1;
        }
    }
    if added > 0 {
        let mut text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
        text.push('\n');
        write_keeping_mode(path, &text).map_err(|e| e.to_string())?;
    }
    Ok(added)
}

/// Writes `path` whole through a file beside it, made with the mode the file had, so private
/// settings are never readable by others for a moment.
fn write_keeping_mode(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut tmp = PathBuf::from(path);
    tmp.as_mut_os_string().push(".fearlezz-companion.tmp");
    let mode = fs::metadata(path).map_or(0o600, |m| m.permissions().mode() & 0o777);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true).mode(mode);
    drop(fs::remove_file(&tmp));
    options.open(&tmp)?.write_all(text.as_bytes())?;
    fs::rename(&tmp, path)
}
