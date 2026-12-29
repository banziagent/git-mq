[← Back to Cards](README.md)

# Quarantined Failure Card

A `quarantined` failure card is a fixed-schema JSON document emitted whenever `git-mq` moves a queue item into an active `Quarantined` failure state. It gives an agent or operator the minimum context needed to diagnose, fix, replace, or cancel the failed submission.

## Emission and Storage

- **When emitted:** `quarantine_item()` writes a card when a batch or scheduler check fails an item (`gate_failed`, `timeout`, `rebase_conflict`, `dep_cycle`, or `unknown`). Cancellations (`cancelled`) and reaped items (`abandoned`) delete any existing failure card instead of emitting one.
- **File path:** `<git-common-dir>/mq/failures/<item_id>.json` (typically `.git/mq/failures/<item_id>.json`), written atomically.
- **Git ref:** `refs/mq/failed/<item_id>` (configurable via `queue.failed_ref_prefix`). `git-mq` moves the item's commit from `refs/mq/queue/<item_id>` to `refs/mq/failed/<item_id>` so the commit stays reachable.
- **Size invariant:** Every serialized card is guaranteed to be at most `2048` bytes (`MAX_FAILURE_JSON_BYTES = 2048`) via `FailureReport::to_bounded_json()`.

## Schema (`FailureReport`, `schema_version = 1`)

All `quarantined` cards serialize `FailureReport` (`src/core/failure.rs`) with `schema_version: 1` and `kind: "quarantined"`.

Fields marked **Optional** use `#[serde(default, skip_serializing_if = "Option::is_none")]` or `#[serde(default, skip_serializing_if = "Vec::is_empty")]` and are omitted from JSON when `None` or empty. `exit_code` has no `skip_serializing_if` attribute and always serializes (as `null` when absent).

| Field | JSON Type | Presence | Description |
| --- | --- | --- | --- |
| `schema_version` | `number` (`u32`) | Required | Schema version. `to_bounded_json()` always sets this to `1`. |
| `kind` | `string` | Required | Card discriminator. Always `"quarantined"` for this card (defaults to `"quarantined"` on deserialize or if empty). |
| `item_id` | `string` | Required | Unique queue item ID (`<slug>-<short_sha>`). |
| `slug` | `string` | Required | Sanitized submission name. |
| `sha` | `string` | Required | Full commit SHA of the quarantined submission. |
| `base_sha` | `string` | Required | Target branch SHA the batch verified or rebased against. |
| `reason` | `string` | Required | Serialized `QuarantineReason` enum value (see table below). |
| `gate` | `string` | Required | Failing gate name, or subsystem name (`"rebase"`, `"scheduler"`, `"dag"`, `"config"`, `"executor"`, `"worktree"`, `"verify_plan"`, `"push"`). |
| `exit_code` | `number \| null` | Required | Process exit code for gate failures. Serializes as `null` when no process exit code exists. |
| `summary` | `string` | Required | One-line failure summary. |
| `tail` | `string` | Required | Trailing output from the failing gate or `git` stderr. Empty string when unavailable. |
| `retry_command` | `string` | Required | Shell command to sync and re-submit a replacement via `git mq submit --replaces <item_id> --wait`. |
| `next_action` | `string` | Required | Direct instructions covering ownership expiry, blocked dependents, fix/replace, extend (`git mq claim`), or cancel. |
| `log_path` | `string` | Required | Path to the full gate log file. Empty string when no gate log was produced (for example, `rebase_conflict` or `dep_cycle`). |
| `failed_ref` | `string` | Required | Git ref preserving the quarantined commit (`refs/mq/failed/<item_id>`). |
| `submitted_by` | `string` | Optional (`Option::is_none`) | Agent or user who submitted the item. |
| `session` | `string` | Optional (`Option::is_none`) | Session identifier attached to the submission. |
| `origin_session` | `string` | Optional (`Option::is_none`) | Originating session identifier inherited from the submission or worktree lease. |
| `worktree_path` | `string` | Optional (`Option::is_none`) | Path to the managed leased worktree, when submitted from one. |
| `branch` | `string` | Optional (`Option::is_none`) | Lease branch name, or the submitted branch name if no lease exists. |
| `lease_id` | `string` | Optional (`Option::is_none`) | Managed worktree lease name, when submitted from a leased worktree. |
| `deps` | `string[]` | Optional (`Vec::is_empty`) | Canonical `--after` dependency IDs or lease names declared on the item. |
| `dependents` | `string[]` | Optional (`Vec::is_empty`) | Live worktree leases that depend on this item's lease. |
| `commits` | `string[]` | Optional (`Vec::is_empty`) | Short commit log lines for the submission. Currently left empty by `quarantine_item()` and omitted. |
| `diff_stat` | `string` | Optional (`Option::is_none`) | Compact diff summary. Currently `None` in `quarantine_item()` and omitted. |
| `timestamp` | `number` (`u64`) | Required | Unix timestamp (seconds) when the item was quarantined. |
| `owner` | `string` | Optional (`Option::is_none`) | Accountable owner of the quarantined item (existing `item.owner`, falling back to `submitted_by`). |
| `owner_expires_at` | `number` (`u64`) | Optional (`Option::is_none`) | Unix timestamp (seconds) when the ownership window expires (`timestamp + max(owner_ttl_secs, 1)`). |
| `blocked` | `string[]` | Optional (`Vec::is_empty`) | `Queued` descendant item IDs currently held behind this quarantined item. |

## `QuarantineReason` Values

`QuarantineReason` (`src/core/state.rs`) serializes with `#[serde(rename_all = "snake_case")]`.

| Value | Emitted on `quarantined` Card | When Used |
| --- | --- | --- |
| `"gate_failed"` | Yes | A verification gate exited non-zero without timing out, or the gate DAG runner returned an execution error (`gate = "dag"`). |
| `"rebase_conflict"` | Yes | `ApplyResult::Conflict` or an apply error occurred while rebasing or cherry-picking the item onto `base_sha` (`gate = "rebase"`). |
| `"dep_failed"` | No (reserved) | Defined in `QuarantineReason` for dependency failure states. The current engine keeps blocked dependents `Queued` (listed in `blocked`) while the parent's owner window is open, and cancels them if the parent is cancelled or abandoned. |
| `"dep_cycle"` | Yes | The scheduler detected a cycle in the `--after` dependency graph (`gate = "scheduler"`). |
| `"timeout"` | Yes | A verification gate exceeded its configured timeout (`fg.timed_out == true`). |
| `"cancelled"` | No (card deleted) | Item was cancelled by a user, superseded via `--replaces`, or cascaded from a cancelled or abandoned parent. `is_cancellation()` is `true`. |
| `"abandoned"` | No (card deleted) | Item's owner window expired and a waiter or drain cycle reaped it (`is_cancellation()` is `true`). Also used on `abandoned_worktree` cards. |
| `"unknown"` | Yes | Non-gate infrastructure failure during drain: trusted config load (`"config"`), executor setup (`"executor"`), worktree preparation (`"worktree"`), `VerifyPlan` validation (`"verify_plan"`), or push error (`"push"`). |

## 2 KB Truncation Budget (`to_bounded_json`)

`FailureReport::to_bounded_json()` guarantees compact JSON output of at most `2048` bytes while preserving valid UTF-8 boundaries:

- `truncate_utf8(s, max_bytes)` keeps the leading UTF-8 bytes up to `max_bytes`.
- `tail_utf8(s, max_bytes)` keeps the trailing UTF-8 bytes up to `max_bytes` so the end of a failing log survives.

The serializer tries 8 progressive budget tiers in order and returns the first compact JSON output whose byte length is `<= 2048`:

| Tier | `summary` (bytes) | `tail` (bytes) | `next_action` (bytes) | `diff_stat` (bytes) | `commits` (count / bytes each) |
| --- | --- | --- | --- | --- | --- |
| 1 | 280 | 900 | unlimited | 320 | 8 / 80 |
| 2 | 200 | 600 | unlimited | 220 | 6 / 72 |
| 3 | 160 | 350 | unlimited | 160 | 5 / 64 |
| 4 | 120 | 180 | unlimited | 120 | 4 / 56 |
| 5 | 96 | 80 | unlimited | 80 | 3 / 48 |
| 6 | 64 | 0 | unlimited | 48 | 2 / 40 |
| 7 | 48 | 0 | unlimited | omitted (`None`) | 0 (omitted) |
| 8 | 32 | 0 | 96 | omitted (`None`) | 0 (omitted) |

`next_action` stays completely untruncated across tiers 1 through 7. The serializer drops `tail`, `diff_stat`, and `commits` before trimming `next_action`.

If tier 8 still exceeds `2048` bytes (for example, when paths or URIs are unusually long), `to_bounded_json()` runs an extreme fallback:

1. Clears `tail`, `diff_stat`, and `commits`.
2. Truncates `deps`, `dependents`, and `blocked` to 4 elements each.
3. Caps individual string fields: `summary` (48), `next_action` (48), `retry_command` (160), `log_path` (160), `failed_ref` (120), `item_id` (64), `slug` (64), `gate` (48), `submitted_by` (64), `session` (160), `origin_session` (160), `worktree_path` (160), `branch` (64), and `lease_id` (64).
4. If the result still exceeds `2048` bytes, clears `deps`, `dependents`, and `blocked` and serializes again.
5. If serialization itself fails, returns a static minimal JSON stub with `reason: "unknown"`.

## Examples

### 1. `gate_failed`

```json
{
  "schema_version": 1,
  "kind": "quarantined",
  "item_id": "fix-auth-a1b2c3d4",
  "slug": "fix-auth",
  "sha": "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678",
  "base_sha": "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432",
  "reason": "gate_failed",
  "gate": "test",
  "exit_code": 101,
  "summary": "gate 'test' failed (exit 101): auth::tests::rejects_expired_token",
  "tail": "failures:\n    auth::tests::rejects_expired_token\ntest result: FAILED. 41 passed; 1 failed; 0 ignored",
  "retry_command": "cd /repo/.worktrees/fix-auth && git mq sync && git mq submit --replaces fix-auth-a1b2c3d4 --wait",
  "next_action": "You own this failure until unix 1735434000 (1 blocked item(s) wait on you: ui-auth-e5f60718). Fix failing gate 'test', then `git mq submit --replaces fix-auth-a1b2c3d4 --wait`; or `git mq cancel fix-auth-a1b2c3d4` (cascades to blocked items). Extend with `git mq claim fix-auth-a1b2c3d4`; if it lapses, a blocked waiter reaps it.",
  "log_path": "/repo/.git/mq/logs/batch-14-test.log",
  "failed_ref": "refs/mq/failed/fix-auth-a1b2c3d4",
  "submitted_by": "worker-1",
  "session": "conversation://7d972308-18a9-428c-8624-de22973849e3",
  "worktree_path": "/repo/.worktrees/fix-auth",
  "branch": "wt/fix-auth",
  "lease_id": "fix-auth",
  "dependents": [
    "ui-auth"
  ],
  "timestamp": 1735432200,
  "owner": "worker-1",
  "owner_expires_at": 1735434000,
  "blocked": [
    "ui-auth-e5f60718"
  ]
}
```

### 2. `rebase_conflict`

```json
{
  "schema_version": 1,
  "kind": "quarantined",
  "item_id": "add-metrics-3c4d5e6f",
  "slug": "add-metrics",
  "sha": "3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f",
  "base_sha": "7a6b5c4d3e2f1098a7b6c5d4e3f2a1b0c9d8e7f6",
  "reason": "rebase_conflict",
  "gate": "rebase",
  "exit_code": null,
  "summary": "rebase conflict in src/engine/drain.rs, src/core/state.rs",
  "tail": "CONFLICT (content): Merge conflict in src/engine/drain.rs\nCONFLICT (content): Merge conflict in src/core/state.rs",
  "retry_command": "git mq wt new fix-add-metrics --owner agent # cherry-pick 3c4d5e6f onto 7a6b5c4d, then: git mq submit --replaces add-metrics-3c4d5e6f --wait",
  "next_action": "You own this failure until unix 1735435800. Resolve the rebase conflict on 7a6b5c4d, then `git mq submit --replaces add-metrics-3c4d5e6f --wait`; or `git mq cancel add-metrics-3c4d5e6f` (cascades to blocked items). Extend with `git mq claim add-metrics-3c4d5e6f`; if it lapses, a blocked waiter reaps it.",
  "log_path": "",
  "failed_ref": "refs/mq/failed/add-metrics-3c4d5e6f",
  "submitted_by": "worker-2",
  "branch": "add-metrics",
  "timestamp": 1735434000,
  "owner": "worker-2",
  "owner_expires_at": 1735435800
}
```

## Proposed: Irreducible Conflict Core

> Status: **Proposed** (not yet implemented in `FailureReport` or `BatchFailDetail`).

Today, `verify_and_land_sub_batch()` flattens `ApplyResult::Conflict { files, .. }` into the free-text `summary` string (`"rebase conflict in <file1>, <file2>"`) and discards the structured file list and landed-peer attribution. Agents must parse `summary` and run extra `git log` queries to understand what moved on `main`.

This proposal adds three optional fields to `FailureReport` (`skip_serializing_if` when `None` or empty) to provide structured conflict attribution inside the existing 2 KB card budget:

| Proposed Field | Rust / JSON Type | Description |
| --- | --- | --- |
| `previous_base_sha` | `Option<String>` (`string`) | The base `main` SHA the agent branched from (`item.base_sha` or merge-base at submission). Enables `git diff <previous_base_sha>..<base_sha> -- <file>` without guessing the old base. |
| `conflicted_files` | `Vec<String>` (`string[]`) | Structured list of conflicting file paths from `ApplyResult::Conflict`. Eliminates parsing `summary`. |
| `conflicted_with` | `Vec<ConflictPeer>` (`object[]`, max 3) | Up to 3 landed commits in `previous_base_sha..base_sha` that touched `conflicted_files`, or the passing peer `A` in a semantic bisect conflict where `[A, B]` failed together while `A` passed alone. |

Each `ConflictPeer` entry has the shape:

```json
{
  "sha": "7a6b5c4d3e2f1098a7b6c5d4e3f2a1b0c9d8e7f6",
  "subject": "drain: record batch retry metrics",
  "item_id": "batch-retries-7a6b5c4d"
}
```

- `sha` (`String`, required): Commit SHA of the conflicting landed change or semantic peer.
- `subject` (`String`, required): First line of the commit message (truncated under the 2 KB budget).
- `item_id` (`Option<String>`, optional): Queue item ID when the peer landed through `git-mq`; omitted for out-of-band commits pushed directly to the target branch.
