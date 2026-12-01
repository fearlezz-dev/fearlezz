# Inference experiment report (saved from the subagent's hand-back)

Files: infer.py (rules), inferred.json, tree.md, compare.py, metrics.py, compare.json, hand_edges.py, raw/.

- 895 threads exported (with subagents); 338 catalog threads read once for sender, branch, worktree.
- 136 evaluable hand edges: 76 right (56%), 51 missing, 8 wrong kind, 1 wrong direction.
- Spawn (part of or came from): recall 80%; 62 of 112 inferred match the hand notes, almost all other 48 are real sender links the notes omitted.
- Part of versus came from: right 34 of 61 (56%): intent, not an event.
- senderThreadId on the first message covers 99% of agent launched threads (111 of 112), across projects; none of 241 person started threads has it. parentThreadId links only subagent wrappers (0% of catalog threads).
- refers to recall 12%, caused by 0%, waits on 0%: need an agent or person to say them.
- replaces: recall 100% (4 of 4), precision 24%; title matching useless; first message hash suggested.
- Same project within 24 h as shares ground: 12% precision, noisy.
- Corrections needed: about 131 strict, about 83 adjusted, plus 27 kind flips.
- 195 of 338 threads get a non derived link; 85% of hand linked ones.
- Not machine findable: person started follow ups without a link, caused by, waits on targets, part of versus came from intent.
- Recommendations: a kind (fan out versus follow up) at launch; continuedFrom for person started follow ups; sender, branch, worktree and PR base in list output; record the target of a thread wait; an inherited env variable for lineage across repositories; hash of first message for duplicates.
