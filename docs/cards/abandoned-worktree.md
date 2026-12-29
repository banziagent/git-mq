[← Back to Cards](README.md)

# Abandoned Worktree Card

Worktree GC creates an `abandoned_worktree` card when a worktree holds unlanded or uncommitted work without an active owner. It shares the `FailureReport` schema (`schema_version = 1`) with `quarantined` failure cards so agents and `git mq failures` consume both through one interface.

## When it is created

`git-mq` writes an `abandoned_worktree` card in three situations:

1. **Expired lease (`sweep_expired_leases`)** — An `Active` lease exceeds its TTL or its owner PID exits while the worktree is dirty, has unlanded commits, or has live dependent leases. The lease moves to `Claimable` and any stale `refs/mq/claimed/<id>` ref is removed.
2. **Orphan scan (`git mq wt adopt --scan`)** — A scan finds an unmanaged, unprotected linked worktree with uncommitted changes or unlanded commits that is not actively queued, testing, or modified in the last 5 minutes. `git-mq` adopts it as a `Claimable` lease.
3. **Post-land stray work (`on_item_settled`)** — A submitted commit lands, but the worktree cannot be reaped because it is protected, dirty, or has additional unlanded commits. The lease moves to `Claimable`.

If an active `quarantined` card already exists for the same lease (`slug` or `lease_id`), worktree GC skips writing an `abandoned_worktree` card to avoid duplicate cards.

## Storage and size bound

- **Path:** `.git/mq/failures/wt-<lease>.json` (under `<git-common-dir>/mq/failures/`). If `<lease>` already starts with `wt-`, the card ID is `<lease>` without double-prefixing.
- **Size limit:** Compact serialized JSON is strictly bounded to `<= 2048` bytes (`MAX_FAILURE_JSON_BYTES`) via `FailureReport::to_bounded_json()`. When a card exceeds the budget, `to_bounded_json()` progressively trims `summary`, `diff_stat`, and `commits` (count and line length) while keeping `next_action` intact unless extreme fallback truncation is required.

## Field reference

Every `abandoned_worktree` card serializes `FailureReport` with `kind = "abandoned_worktree"`. Fields marked **Differs from `quarantined`** carry worktree-specific values or remain empty. Optional fields with `skip_serializing_if` are omitted from JSON when `None` or empty.

| Field | Type | Value for `abandoned_worktree` | Differs from `quarantined` |
| --- | --- | --- | --- |
| `schema_version` | `u32` | Always `1`. | Same |
| `kind` | `string` | `"abandoned_worktree"`. | Yes (`"quarantined"`) |
| `item_id` | `string` | `wt-<lease>` (or `<lease>` if already prefixed with `wt-`). | Yes (queue item ID) |
| `slug` | `string` | Lease name. | Same role |
| `sha` | `string` | Worktree `HEAD` SHA (falls back to `lease.branch` ref, or `""`). | Same role |
| `base_sha` | `string` | Base commit from `refs/mq/base/<lease>`, merge-base with target, or `target_sha`. | Same role |
| `reason` | `string` | `"abandoned"`. | Yes (gate/rebase/dep reason) |
| `gate` | `string` | `"worktree"`. | Yes (gate name) |
| `exit_code` | `i32 \| null` | Always `null` (serialized explicitly). | Yes (gate exit code) |
| `summary` | `string` | Reason the worktree became claimable (TTL expired, owner PID exited, orphan scan, or stray changes after landing). | Yes |
| `tail` | `string` | Always `""`. | Yes (gate output tail) |
| `retry_command` | `string` | `cd <worktree_path> && git mq sync && git mq submit`. | Yes (checkout/rebase command) |
| `next_action` | `string` | Exact claim, resume, and submit/archive instructions for the card. | Yes |
| `log_path` | `string` | Always `""`. | Yes (gate log file path) |
| `failed_ref` | `string` | Always `""`. | Yes (`refs/mq/failed/<id>`) |
| `submitted_by` | `string?` | Previous lease owner, if known. Omitted when `None`. | Same role |
| `session` | `string?` | Last active session on the lease (falls back to `origin_session`). Omitted when `None`. | Same role |
| `origin_session` | `string?` | Original creator session (`lease.origin_session`, falling back to `lease.session`), preserved across claims. Omitted when `None`. | Highlighted for handoff |
| `worktree_path` | `string?` | Absolute path to the worktree on disk (`Some(lease.path)`). | Always populated |
| `branch` | `string?` | Checked-out branch name, or `"HEAD"` when detached (`Some(lease.branch)`). | Always populated |
| `lease_id` | `string?` | Lease name (`Some(lease.name)`). | Always populated |
| `deps` | `string[]?` | Upstream lease dependencies from `lease.deps`. Omitted when empty. | Lease DAG deps |
| `dependents` | `string[]?` | Live downstream leases depending on this lease. Omitted when empty. | Live lease dependents |
| `commits` | `string[]?` | Up to 10 `git log --oneline <base_sha>..<sha>` entries (capped to at most 8 by `to_bounded_json()`). Omitted when empty. | Populated from worktree |
| `diff_stat` | `string?` | `git diff --stat <base_sha>..<sha>` and/or `git status --short` (joined by `\n[uncommitted]\n` when both exist). Omitted when `None`. | Populated from worktree |
| `timestamp` | `u64` | Unix timestamp (seconds) when the card was written. | Same |
| `owner` | `string?` | Always `None` (omitted). | Yes (quarantine owner) |
| `owner_expires_at` | `u64?` | Always `None` (omitted). | Yes (owner window expiry) |
| `blocked` | `string[]?` | Always empty (omitted). | Yes (blocked queue items) |

## JSON example

```json
{
  "schema_version": 1,
  "kind": "abandoned_worktree",
  "item_id": "wt-auth-refresh",
  "slug": "auth-refresh",
  "sha": "4f8c2a1d9e7b6c5a4d3e2f1a0b9c8d7e6f5a4b3c",
  "base_sha": "1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b",
  "reason": "abandoned",
  "gate": "worktree",
  "exit_code": null,
  "summary": "lease 'auth-refresh' TTL expired with unlanded/dirty work",
  "tail": "",
  "retry_command": "cd /repo/.worktrees/auth-refresh && git mq sync && git mq submit",
  "next_action": "Run `git mq claim wt-auth-refresh --owner <agent>`, resume in /repo/.worktrees/auth-refresh, and run `git mq submit` (or `git mq wt rm auth-refresh --archive`).",
  "log_path": "",
  "failed_ref": "",
  "submitted_by": "worker-2",
  "session": "session://worker-2",
  "origin_session": "session://worker-2",
  "worktree_path": "/repo/.worktrees/auth-refresh",
  "branch": "wt/auth-refresh",
  "lease_id": "auth-refresh",
  "deps": ["auth-types"],
  "dependents": ["auth-ui"],
  "commits": [
    "4f8c2a1 refresh expired oauth tokens before retry",
    "9c1e7b0 add token expiry test fixtures"
  ],
  "diff_stat": "src/auth.rs | 42 ++++++++++---\n 1 file changed, 33 insertions(+), 9 deletions(-)\n[uncommitted]\n M src/auth.rs",
  "timestamp": 1735430400
}
```

## Claiming and resolving

List unclaimed cards with `git mq failures` (add `--all` to include actively claimed cards). The CLI prints `ABANDONED <item_id> [abandoned_worktree] worktree=<worktree_path>: <summary>` followed by the `next` instruction. Both `wt-<lease>` and the bare `<lease>` name match when filtering or claiming.

1. **Claim the card:**
   ```sh
   git mq claim wt-auth-refresh --owner <agent>
   ```
   Use `--next` instead of an ID to claim the oldest unclaimed card. Unlike `quarantined` cards, `abandoned_worktree` cards have no submitter owner window, so any agent can claim them. Winning the CAS lock on `refs/mq/claimed/<item_id>` transitions the lease from `Claimable` to `Active`, increments `lease.generation`, sets the new `owner` and TTL (preserving `origin_session`), and deletes `.git/mq/failures/<item_id>.json`.
2. **Resume and submit:**
   ```sh
   cd /repo/.worktrees/auth-refresh
   git mq sync
   git mq submit
   ```
3. **Or archive and remove:**
   If the work is obsolete, archive the worktree snapshot and remove the lease instead of submitting:
   ```sh
   git mq wt rm auth-refresh --archive
   ```
