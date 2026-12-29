[← Back to README](../../README.md)

# JSON Cards

`git-mq` emits compact JSON cards for agent handoff, conflict reporting, and CLI automation (`--json` or non-TTY stdout). Persisted failure and worktree cards enforce a strict `<= 2048` byte JSON limit (`MAX_FAILURE_JSON_BYTES`, `schema_version = 1`).

## Card Index

| Card | Emitted by | Stored / Ephemeral | Doc |
| --- | --- | --- | --- |
| `quarantined` (`FailureReport`) | `git mq drain`, `git mq submit --wait`, `git mq failures` | Stored at `.git/mq/failures/<item_id>.json` (`<= 2048` B) | [quarantined.md](quarantined.md) |
| `abandoned_worktree` (`FailureReport`) | Worktree GC, `git mq wt adopt --scan`, `git mq failures` | Stored at `.git/mq/failures/wt-<lease>.json` (`<= 2048` B) | [abandoned-worktree.md](abandoned-worktree.md) |
| `preflight_conflict`, `OverlapWarning`, `SubmitResult` | `git mq submit --json` (and `--wait --json`) | Ephemeral (stdout JSON) | [submit-and-preflight.md](submit-and-preflight.md) |
| `SyncReport`, `ClaimReport`, `ClaimLease`, `FixReport` | `git mq sync --json`, `git mq claim --json`, `git mq fix --json` | Ephemeral (stdout JSON; `ClaimLease` stored in `refs/mq/claimed/<item_id>`) | [sync-claim-fix.md](sync-claim-fix.md) |
| `WhoReport` | `git mq who <rev> --json`, MCP `mq_who` | Ephemeral (resolved from `state.json` per-item `landed_sha`) | [quarantined.md](quarantined.md#commit-attribution-git-mq-who) |

## Conflict Resolution & Attribution

Conflict cards stay within the `<= 2048` byte budget without guessing peer attribution during drain or bisect:

- `FailureReport.conflicted_files` lists the exact NUL-parsed conflicting file paths (never truncated mid-path, omitted when empty).
- `next_action` on `rebase_conflict` cards directs the agent to inspect landed changes with `git log --oneline <sha>..<base_sha> -- <file>` and `git mq who <sha>`.
- `git mq who <rev>` (and MCP `mq_who`) resolves a commit SHA against per-item `landed_sha` entries in `state.json` and returns `{ status, sha, item_id, slug, state, branch, group, submitted_by, session, origin_session, after, finished_at }`, or `status: "external"` when unrecorded.
