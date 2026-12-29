[← Back to Cards](README.md)

# Sync, Claim & Fix Cards

`git mq sync --json`, `git mq claim --json`, and `git mq fix --json` emit compact single-line JSON on stdout. JSON output is also automatic when stdout is not a TTY. Examples below are pretty-printed for readability.

---

## Sync Report (`git mq sync --json`)

`SyncReport` (`src/engine/sync.rs`) reports the result of rebasing a clean worktree onto the latest target branch tip, or restacking a managed leased worktree onto its dynamic `--from` parent base.

### Fields

| Field | Type | Description |
| --- | --- | --- |
| `status` | `string` | Sync outcome: `"up_to_date"`, `"synced"`, or `"conflict"`. |
| `target_branch` | `string` | Configured target branch name (for example, `"main"`). |
| `target_sha` | `string` | Resolved target commit SHA. For leased worktrees with `--from` parents, this is the resolved parent base or ephemeral diamond merge-base SHA. |
| `head_sha` | `string` | Worktree `HEAD` SHA after sync. On `"conflict"`, this remains the pre-rebase `HEAD`. |
| `behind_before` | `number` | Commit count `HEAD` trailed `target_sha` before rebasing (`0` when `"up_to_date"`). |
| `conflicted_files` | `string[]` | Conflicted file paths when `status` is `"conflict"`. Empty array `[]` otherwise. |
| `next_action` | `string` | Next command or manual recovery guidance. |

### Status Values & Exit Codes

| `status` | Exit Code | Meaning |
| --- | --- | --- |
| `"up_to_date"` | `0` | Worktree already contains `target_sha` (and matches `refs/mq/base/<name>` for leased worktrees). |
| `"synced"` | `0` | Worktree rebased cleanly. Leased worktrees also advance `refs/mq/base/<name>`. |
| `"conflict"` | `1` | Rebase stopped on conflicts. Resolve `conflicted_files` manually. |

Notes:
- A dirty worktree or unresolvable target branch exits non-zero with an error before emitting `SyncReport`.
- Inside an active leased worktree, `git mq sync` auto-renews the lease TTL on all three outcomes.

### Example (Sync Conflict)

```json
{
  "status": "conflict",
  "target_branch": "main",
  "target_sha": "a1b2c3d4e5f6789012345678901234567890abcd",
  "head_sha": "f0e1d2c3b4a5968778695a4b3c2d1e0f12345678",
  "behind_before": 3,
  "conflicted_files": [
    "src/api/router.rs",
    "src/api/auth.rs"
  ],
  "next_action": "Rebase conflict (CONFLICT (content): Merge conflict in src/api/router.rs). Run `git rebase a1b2c3d4` and resolve manually."
}
```

---

## Claim Report & Claim Lease (`git mq claim --json`)

`ClaimReport` and `ClaimLease` (`src/engine/claim.rs`) report atomic Compare-And-Swap (CAS) claim acquisition on a quarantined failure card or abandoned worktree via `refs/mq/claimed/<item_id>`.

### `ClaimReport` Fields

| Field | Type | Always Present | Description |
| --- | --- | --- | --- |
| `status` | `string` | Yes | Outcome of the claim attempt. |
| `lease` | `ClaimLease \| null` | Yes | Acquired lease on `"claimed"`, or current holder's lease on `"already_claimed"`. `null` otherwise. |
| `failure` | `FailureReport \| null` | Yes | Embedded failure or abandoned-worktree card on `"claimed"`. `null` otherwise. |
| `worktree_path` | `string` | No (omitted if `None`) | Path to the associated leased or abandoned worktree when present on the claimed card. |
| `next_action` | `string` | Yes | Explicit instruction for the caller. |

`failure` embeds the full `FailureReport` struct directly when `status` is `"claimed"`. Unlike `git mq failures --latest --json`, `ClaimReport` does not run `to_bounded_json()` on the embedded `failure` object.

### `ClaimLease` Fields

Stored as JSON in the commit body of `refs/mq/claimed/<item_id>`:

| Field | Type | Description |
| --- | --- | --- |
| `item_id` | `string` | ID of the claimed failure card or abandoned worktree. |
| `owner` | `string` | Owner identifier from `--owner` (default `"agent"`). |
| `claimed_at` | `number` | Unix timestamp in seconds when the lease was created. |
| `expires_at` | `number` | Unix timestamp in seconds when the lease expires (`claimed_at + ttl`). |
| `lease_sha` | `string` | Git commit SHA written to `refs/mq/claimed/<item_id>`. |

### Status Values & Exit Codes

| `status` | Exit Code | `lease` | `failure` | Meaning |
| --- | --- | --- | --- | --- |
| `"claimed"` | `0` | `ClaimLease` | `FailureReport` | CAS ref update succeeded and owner window extended (for quarantined items). |
| `"already_claimed"` | `1` | `ClaimLease` | `null` | Another live owner holds an unexpired claim. |
| `"none_available"` | `1` | `null` | `null` | No matching or unclaimed cards remain. |
| `"owner_expired"` | `1` | `null` | `null` | Quarantined item's owner window lapsed. Ownership is never revived. |
| `"owned_by_submitter"` | `1` | `null` | `null` | Auto-selection (`--next` or no `id`) skipped an item still owned by its submitter. Claim explicitly by `id` for handoff. |
| `"handoff_limit"` | `1` | `null` | `null` | Explicit handoff exceeded `MAX_OWNER_TRANSFERS`. The temporary claim ref is deleted. |

### Example (Claimed Quarantined Failure)

```json
{
  "status": "claimed",
  "lease": {
    "item_id": "20260410-183012-feat-auth",
    "owner": "worker-2",
    "claimed_at": 1775845820,
    "expires_at": 1775847620,
    "lease_sha": "7c9e6679742540de944be07fc1f90ae7abcdef01"
  },
  "failure": {
    "schema_version": 1,
    "kind": "quarantined",
    "item_id": "20260410-183012-feat-auth",
    "slug": "feat-auth",
    "sha": "4b825dc642cb6eb9a060e54bf8d69288fbee4904",
    "base_sha": "a1b2c3d4e5f6789012345678901234567890abcd",
    "reason": "gate_failed",
    "gate": "cargo test",
    "exit_code": 101,
    "summary": "test auth::refresh_token_expired FAILED",
    "tail": "assertion `left == right` failed\n  left: 401\n right: 200",
    "retry_command": "cargo test auth::refresh_token_expired",
    "next_action": "Fix failing gate 'cargo test' and resubmit.",
    "log_path": ".git/mq/logs/20260410-183012-feat-auth.log",
    "failed_ref": "refs/mq/failed/20260410-183012-feat-auth",
    "worktree_path": "/repo/.worktrees/feat-auth",
    "branch": "wt/feat-auth",
    "lease_id": "feat-auth",
    "timestamp": 1775845815,
    "owner": "worker-1",
    "owner_expires_at": 1775847615
  },
  "worktree_path": "/repo/.worktrees/feat-auth",
  "next_action": "Resume in /repo/.worktrees/feat-auth, fix failing gate 'cargo test', and run `git mq submit`."
}
```

---

## Fix Report (`git mq fix --json`)

`FixReport` (`src/engine/fixer.rs`) reports the result of claiming a failure card and dispatching the `[fixer] command` configured in `.mq.toml`.

### Fields

| Field | Type | Always Present | Description |
| --- | --- | --- | --- |
| `status` | `string` | Yes | Dispatch or execution outcome. |
| `item_id` | `string` | No (omitted if `None`) | Target failure card ID (selected, requested, or exhausted). |
| `attempt` | `number` | Yes | 1-based attempt number reserved for this item (`0` if not dispatched). |
| `worktree` | `string` | No (omitted if `None`) | Worktree directory path where the fixer runs (or would run in `"dry_run"`). |
| `pid` | `number` | No (omitted if `None`) | Spawned fixer PID (foreground or background wrapper), or active watcher PID on `"watched"`. |
| `prompt` | `string` | No (omitted if `None`) | Rendered 3-way-exit prompt. Populated only when `status` is `"dry_run"`. |
| `next_action` | `string` | Yes | Summary, exit status, or log file path. |

### Status Values & Exit Codes

`git mq fix` exits `1` only when `status` is `"failed"`. Every other `status` exits `0`.

| `status` | Exit Code | Meaning |
| --- | --- | --- |
| `"completed"` | `0` | Foreground fixer process exited with code `0`. |
| `"failed"` | `1` | Foreground fixer process exited non-zero. |
| `"spawned"` | `0` | Background fixer wrapper (`--background`) started. `pid` is the wrapper PID and `next_action` gives the log path. |
| `"dry_run"` | `0` | `--dry-run` rendered `prompt` without claiming or spawning. |
| `"disabled"` | `0` | `[fixer] command` is empty in `.mq.toml`. |
| `"at_capacity"` | `0` | Running fixer count reached `[fixer] max_concurrent`. |
| `"watched"` | `0` | Requested `--item` has an active watcher process (`pid` is set) and `--force` was not passed. |
| `"empty"` | `0` | `--dry-run` found no matching failure card. |
| `"none_available"` | `0` | No eligible failure cards remained for automatic dispatch. |
| `"max_attempts_reached"` | `0` | Candidate failure exhausted `[fixer] max_attempts`. `attempt` equals `max_attempts`. |
| `ClaimReport.status` | `0` | When an explicit `--item` cannot be claimed, `FixReport.status` forwards the underlying `ClaimReport.status` (`"already_claimed"`, `"owner_expired"`, `"handoff_limit"`, `"owned_by_submitter"`, or `"none_available"`). |

### Example (Background Fixer Spawned)

```json
{
  "status": "spawned",
  "item_id": "20260410-183012-feat-auth",
  "attempt": 1,
  "worktree": "/repo/.worktrees/feat-auth",
  "pid": 48219,
  "next_action": "Fixer spawned (pid 48219); log at /repo/.git/mq/fixers/20260410-183012-feat-auth.log"
}
```
