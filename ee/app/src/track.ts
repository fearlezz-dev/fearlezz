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
turns: number, 
/**
 * Its title, as its chat is named, when the agent said.
 */
title?: string | null, 
/**
 * The agent's latest word on what it does.
 */
word?: Report | null, } & ({ "standing": "working" } | { "standing": "needs_you", 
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

export type Report = { 
/**
 * The session that said it.
 */
session: SessionKey, 
/**
 * When, in milliseconds since the epoch.
 */
at: number, 
/**
 * What it said.
 */
words: string, };

export type Inbox = { 
/**
 * When it was read, in milliseconds since the epoch.
 */
now: number, 
/**
 * The groups.
 */
groups: Array<Group>, };

export type Group = { 
/**
 * Their kind.
 */
kind: WaitKind, 
/**
 * The waits, oldest first.
 */
waits: Array<Wait>, };

export type Wait = { 
/**
 * Its id in the person's space.
 */
id: number, 
/**
 * What it is for.
 */
kind: WaitKind, 
/**
 * The ask, as the agent's tool put it.
 */
ask: Question, 
/**
 * The agent's last chat message before it asked, as it is.
 */
last_message?: string | null, 
/**
 * Since when it waits, in milliseconds since the epoch.
 */
since: number, 
/**
 * How it is answered.
 */
closes: Closes, 
/**
 * The answer taken while it waits for GitHub to carry it out; it stays open until then.
 */
taken?: Taken | null, 
/**
 * Why GitHub last refused to carry out an answer, in plain words; the wait stays open.
 */
refused?: string | null, 
/**
 * How it closed; none while it is open.
 */
closed?: Closed | null, 
/**
 * Counts up from 1 with each change; an answer names the version it answers.
 */
version: number, } & ({ "by": "session", 
/**
 * The session.
 */
session: SessionKey, 
/**
 * The place in the session of the signal that asked.
 */
n: number, } | { "by": "work", 
/**
 * The work.
 */
work: WorkAsk, });

export type Asker = { "by": "session", 
/**
 * The session.
 */
session: SessionKey, 
/**
 * The place in the session of the signal that asked.
 */
n: number, } | { "by": "work", 
/**
 * The work.
 */
work: WorkAsk, };

export type WorkAsk = { 
/**
 * The work's id on the host.
 */
work: string, 
/**
 * Its GitHub repository, `owner/name`.
 */
repository: string, 
/**
 * Its branch.
 */
branch: string, 
/**
 * Its pull request.
 */
pull: number, 
/**
 * The pull request's title.
 */
title: string, 
/**
 * The head the ask is about: a merge merges exactly this commit.
 */
head: string, 
/**
 * The work's page on the host.
 */
path: string, };

export type Taken = { 
/**
 * Where.
 */
where: Where, 
/**
 * When, in milliseconds since the epoch.
 */
at: number, } & ({ "answer": "option", 
/**
 * Its place in the ask's options.
 */
index: number, } | { "answer": "words", 
/**
 * What they said.
 */
words: string, } | { "answer": "yes" } | { "answer": "no" }) & ({ "who": "person" } | { "who": "full_send", 
/**
 * The rule that chose the answer.
 */
rule: Rule, });

export type WaitKind = "question" | "permission" | "merge" | "accept" | "look" | "by_hand" | "full_send";

export type Question = { 
/**
 * The question, or what a permission prompt asks to allow, in the tool's words.
 */
words: string, 
/**
 * Its options, when it has some.
 */
options?: Array<Choice>, 
/**
 * The option the agent recommends, by its place in `options`, from 0.
 */
recommended?: number | null, };

export type Choice = { 
/**
 * The option as the agent put it.
 */
label: string, 
/**
 * What it means, when the agent said.
 */
about?: string | null, };

export type Closes = "choice" | "yes_no";

export type Closed = { "how": "answered", 
/**
 * Where.
 */
where: Where, 
/**
 * When, in milliseconds since the epoch.
 */
at: number, } & ({ "answer": "option", 
/**
 * Its place in the ask's options.
 */
index: number, } | { "answer": "words", 
/**
 * What they said.
 */
words: string, } | { "answer": "yes" } | { "answer": "no" }) & ({ "who": "person" } | { "who": "full_send", 
/**
 * The rule that chose the answer.
 */
rule: Rule, }) | { "how": "moved_on", 
/**
 * When, in milliseconds since the epoch.
 */
at: number, } | { "how": "settled", 
/**
 * When, in milliseconds since the epoch.
 */
at: number, };

export type Answer = { "answer": "option", 
/**
 * Its place in the ask's options.
 */
index: number, } | { "answer": "words", 
/**
 * What they said.
 */
words: string, } | { "answer": "yes" } | { "answer": "no" };

export type Who = { "who": "person" } | { "who": "full_send", 
/**
 * The rule that chose the answer.
 */
rule: Rule, };

export type Where = "host" | "tool";

export type Rule = "allow" | "recommended" | "approve";

export type FullSend = { 
/**
 * The session.
 */
session: SessionKey, 
/**
 * Who asked for it: the agent, through a wait, or none when the person marked it unasked.
 */
requested_by?: Requester | null, 
/**
 * The login of the person who approved it.
 */
approved_by: string, 
/**
 * Since when, in milliseconds since the epoch.
 */
since: number, };

export type Requester = "agent";

export type StatusAnswer = { "status": "delivered" } | { "status": "idle", 
/**
 * The agent's last chat message, when its companion sent one.
 */
last_word?: string | null, } | { "status": "ended", 
/**
 * The agent's last chat message, when its companion sent one.
 */
last_word?: string | null, } | { "status": "reported", 
/**
 * What it said.
 */
words: string, 
/**
 * When, in milliseconds since the epoch.
 */
at: number, };

export type Tree = { 
/**
 * When it was read, in milliseconds since the epoch.
 */
now: number, 
/**
 * The efforts at the top.
 */
efforts: Array<Row>, };

export type Row = { 
/**
 * The effort.
 */
effort: Effort, 
/**
 * Where it stands, rolled up from its sessions, their open waits and its parts.
 */
standing: Rolled, 
/**
 * Its sessions, newest activity first.
 */
sessions: Array<Member>, 
/**
 * Its parts, the same way.
 */
parts: Array<Row>, };

export type Member = { 
/**
 * The session where it stands now.
 */
session: Session, 
/**
 * How it came to be attached.
 */
by: Source, };

export type Rolled = "needs_you" | "working" | "quiet" | "ended" | "idle";

export type Effort = { 
/**
 * Its id in the person's space.
 */
id: number, 
/**
 * What it is, in a few words.
 */
title: string, 
/**
 * The effort it is part of, if any.
 */
parent?: number | null, 
/**
 * What it takes to be done.
 */
done: Done, 
/**
 * When it was made, in milliseconds since the epoch.
 */
made: number, 
/**
 * Who made it: the person, or an agent that named it.
 */
by: Source, 
/**
 * When it was done, once it is; open until then.
 */
finished?: Finished | null, };

export type Done = "landed" | "proven" | "released" | "by_hand";

export type Finished = { 
/**
 * When, in milliseconds since the epoch.
 */
at: number, 
/**
 * How it was found.
 */
by: Source, };

export type Source = "seen" | "told" | "person";

export type Detail = { 
/**
 * When it was read, in milliseconds since the epoch.
 */
now: number, 
/**
 * The effort, its sessions and its parts.
 */
row: Row, 
/**
 * Its links, from it and to it.
 */
links: Array<Link>, 
/**
 * What happened, newest first.
 */
events: Array<Event>, };

export type Event = { 
/**
 * When, in milliseconds since the epoch.
 */
at: number, } & ({ "what": "attached", 
/**
 * The attachment.
 */
attachment: Attachment, } | { "what": "linked", 
/**
 * The link.
 */
link: Link, } | { "what": "reported", 
/**
 * The report.
 */
report: Report, } | { "what": "waited", 
/**
 * The wait.
 */
wait: Wait, } | { "what": "finished", 
/**
 * How that was found.
 */
by: Source, });

export type Happened = { "what": "attached", 
/**
 * The attachment.
 */
attachment: Attachment, } | { "what": "linked", 
/**
 * The link.
 */
link: Link, } | { "what": "reported", 
/**
 * The report.
 */
report: Report, } | { "what": "waited", 
/**
 * The wait.
 */
wait: Wait, } | { "what": "finished", 
/**
 * How that was found.
 */
by: Source, };

export type Link = { 
/**
 * The subject.
 */
from: number, 
/**
 * How it links.
 */
link: LinkKind, 
/**
 * The object.
 */
to: number, 
/**
 * How it was found.
 */
by: Source, 
/**
 * When, in milliseconds since the epoch.
 */
at: number, };

export type LinkKind = "part_of" | "came_from" | "replaces" | "waits_on" | "stacked_on" | "caused_by" | "shares_ground_with" | "refers_to";

export type LinkGroup = "structure" | "lineage" | "order" | "cause" | "context";

export type Attachment = { 
/**
 * The session.
 */
session: SessionKey, 
/**
 * The effort.
 */
effort: number, 
/**
 * How it was found.
 */
by: Source, 
/**
 * When, in milliseconds since the epoch.
 */
at: number, };
