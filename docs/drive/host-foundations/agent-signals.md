# Agent session signals: inventory (2026-12-01)

A record of its day: agent session tracking was dropped on 2026-12-22 and is removed.

Saved from the inventory subagent's hand-back (its own write was refused).

## Summary
1. Claude Code has the widest hook set (SessionStart, SessionEnd, UserPromptSubmit, PreToolUse, PostToolUse, PermissionRequest, Notification with idle_prompt, Stop, SubagentStart/Stop, PreCompact/PostCompact). Global hooks in ~/.claude/settings.json.
2. Codex has nearly the same events (no idle event). Global hooks in ~/.codex/hooks.json. Subagent hooks carry the parent's session_id.
3. Antigravity: 6 events (SessionStart, PreToolUse, PostToolUse, PreInvocation, PostInvocation, Stop); permission is an "ask" inside PreToolUse; no subagent or idle events; ~/.gemini/config/hooks.json.
4. Cursor (third party sources only): beforeSubmitPrompt, subagentStart/Stop, stop; ~/.cursor/hooks.json. Not installed here.
5. T3 Code: no hook API; state in ~/.t3/userdata/statev2.sqlite; projection_threads has pending_approval_count and pending_user_input_count (waits on the person); orchestration_v2_projection_subagents links parent to child.
6. No tool documents a session id env variable for child processes; no MCP server learns the calling session. Hooks must write session state; MCP can only read it.
7. No hook input carries the git branch; read it from git in the hook, the Claude transcript's gitBranch, or T3's projection_threads.branch.
8. Claude sessions: ~/.claude/projects/<cwd>/<sessionId>.jsonl (sessionId, cwd, gitBranch, entrypoint, isSidechain, pr-link, custom-title, cost-state); subagents in <sessionId>/subagents/ with meta.json (agentType, description, spawnDepth, model, finished).
9. Codex sessions: ~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl (session_meta: session_id, cwd, source); ~/.codex/state_5.sqlite has thread_spawn_edges.

## Gaps and fills
1. No session id in child env: SessionStart hook writes {session_id, cwd, pid} to a companion state folder; match by cwd and parent pid.
2. MCP cannot tell its caller: hooks write, MCP reads by cwd.
3. No idle event in Codex or Antigravity: treat Stop as waiting for the person until the next prompt or tool use; Claude uses Notification idle_prompt.
4. No git branch in hook input: git rev-parse in the hook.
5. Parent links differ per tool (Claude subagent folder, Codex spawn edges, T3 subagents projection).
6. T3 waiting state lives in its database (read only).
7. Antigravity and Cursor unverified locally: record real payloads when building.
8. Official pages moved or truncated: fetch full schemas at build time.

Sources: code.claude.com/docs/en/hooks, learn.chatgpt.com/docs/hooks, antigravity.google/docs/hooks, third party Cursor guides, T3 issues 42197 and 38361.
