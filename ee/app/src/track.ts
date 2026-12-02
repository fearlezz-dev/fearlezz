// Generated from crates/fearlezz-track by ee/host-tests/tests/types.rs; do not edit.
// FEARLEZZ_WRITE_TYPES=1 cargo test --manifest-path ee/Cargo.toml --test types

export type Session = { 
/**
 * Which session.
 */
key: SessionKey, 
/**
 * Where it works now: each part as the newest signal that named it says.
 */
place: Place, 
/**
 * The session that started it, when its agent tool said.
 */
parent?: SessionKey | null, 
/**
 * When its first signal was.
 */
started: number, 
/**
 * When its newest signal was.
 */
last: number, 
/**
 * Since when it stands where it stands.
 */
since: number, 
/**
 * How many prompts the person sent it.
 */
turns: number, } & ({ "standing": "working" } | { "standing": "needs_you", 
/**
 * What it needs.
 */
why: Need, } | { "standing": "quiet" } | { "standing": "ended" });

export type Standing = { "standing": "working" } | { "standing": "needs_you", 
/**
 * What it needs.
 */
why: Need, } | { "standing": "quiet" } | { "standing": "ended" };

export type Need = "permission" | "input" | "turn";

export type SessionKey = { 
/**
 * The agent tool.
 */
agent: Agent, 
/**
 * The tool's own id of the session.
 */
id: string, };

export type Agent = "claude_code" | "codex" | "antigravity" | "cursor" | "other";

export type Place = { 
/**
 * The GitHub repository of the folder's `origin`, `owner/name`.
 */
repository?: string | null, 
/**
 * The branch checked out.
 */
branch?: string | null, 
/**
 * The folder's own name, never its path.
 */
folder?: string | null, };
