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

## Irreducible Conflict Core (Proposed)

> Status: **Proposed** (not yet implemented across all conflict cards).

Three minimal fields give an agent enough context across `quarantined`, `preflight_conflict`, and `sync` conflict cards to resolve conflicts without blind guessing:

- `previous_base_sha`: the base `main` SHA the agent branched from.
- `conflicted_files`: structured list of conflicting file paths.
- `conflicted_with`: up to 3 `{ sha, subject, item_id? }` entries naming the landed commits or bisect peer that collided.
