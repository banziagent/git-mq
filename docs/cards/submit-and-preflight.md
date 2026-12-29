[← Back to Cards](README.md)

# Submit, Preflight Conflict & Overlap Cards

`git mq submit` emits compact single-line JSON on stdout when `--json` is passed or when stdout is not a TTY. These payloads report synchronous preflight failures before enqueue, immediate enqueue receipts with optional overlap warnings, or terminal wait outcomes when `--wait` is set.

---

## Preflight Conflict

Before enqueuing a commit, `git mq submit` runs an in-memory `git merge-tree --write-tree --name-only` check against the target branch tip. This check does not mutate any worktree. If the merge conflicts, `git mq submit` rejects the commit without creating a queue ref or running `hooks.pre_submit`.

- **Exit code:** `1`
- **Source:** `PreflightConflictError` in `src/engine/queue.rs`, formatted by `cmd_submit` in `src/cli/commands.rs`.

### Fields

| Field | Type | Description |
| :--- | :--- | :--- |
| `status` | `string` | Always `"preflight_conflict"`. |
| `target_branch` | `string` | Resolved target branch name. |
| `target_sha` | `string` | Full 40-character SHA of the target branch tip. |
| `conflicted_files` | `string[]` | Conflicting file paths parsed from `git merge-tree`. Falls back to `["(unknown conflicted file)"]` if no path could be parsed. |
| `next_action` | `string` | `"Run git mq sync to rebase onto <target_branch> and resolve conflicts"`. |

### When Preflight Is Skipped

`git mq submit` skips the preflight check and proceeds directly to enqueue when any of these conditions hold:

- `--no-preflight` is passed.
- Any `--after` dependency (including dependencies inherited from a leased worktree) has not landed yet.
- The target branch SHA cannot be resolved.
- The installed Git binary does not support `git merge-tree --write-tree` (or `--merge-base` for leased worktrees).

### Example

```json
{
  "status": "preflight_conflict",
  "target_branch": "main",
  "target_sha": "8f3c2a1b4d5e6f708192a3b4c5d6e7f8091a2b3c",
  "conflicted_files": [
    "src/engine/queue.rs",
    "src/cli/commands.rs"
  ],
  "next_action": "Run git mq sync to rebase onto main and resolve conflicts"
}
```

---

## In-Flight Overlap Warning

After enqueue, `submit_with_side_effects` runs `detect_inflight_overlaps` to check whether the new commit touches files also edited by other active queue items.

- **Behavior:** Advisory and non-blocking. Overlaps never fail a submission or change the exit code.
- **Scope:** Checks other items in `Queued` or `Testing` state. Skips the submitted item itself and any item already listed in its `after` dependencies.
- **Diff base:** Diffs each item against its `base_sha`, falling back to `state.target_sha` when `base_sha` is absent.
- **Emission:** Attached as the `overlaps` array on the non-`--wait` submit JSON payload when at least one overlap exists. Omitted when empty.
- **Source:** `OverlapWarning` and `detect_inflight_overlaps` in `src/engine/queue.rs`, populated in `src/engine/app.rs`.

### Fields

| Field | Type | Description |
| :--- | :--- | :--- |
| `item_id` | `string` | ID of the overlapping in-flight queue item. |
| `state` | `string` | Current state of that item: `"queued"` or `"testing"`. |
| `files` | `string[]` | Sorted, deduplicated list of file paths modified by both items. |

### Example

```json
{
  "item_id": "fix-parser-a1b2c3d4",
  "state": "testing",
  "files": [
    "src/core/state.rs",
    "src/engine/queue.rs"
  ]
}
```

---

## Submit Result

`submit_with_side_effects` (`src/engine/app.rs`) returns a `SubmitResult` containing `item`, `overlaps`, `auto_drain_spawned`, and an optional `watch_guard`. The CLI JSON output depends on whether `--wait` is set.

### Immediate Enqueue (`git mq submit --json`)

Emitted immediately after the queue ref and state update commit.

- **Exit code:** `0`

#### Always-Present Fields

| Field | Type | Description |
| :--- | :--- | :--- |
| `id` | `string` | Queue item ID (`<slug>-<8-char-sha>`). |
| `slug` | `string` | Sanitized name, lease name, or branch slug. |
| `sha` | `string` | Full 40-character commit SHA. |
| `ref_name` | `string` | Published Git queue ref (for example, `refs/mq/queue/<id>`). |
| `priority` | `string` | Scheduling priority: `"low"`, `"normal"`, `"high"`, or `"urgent"`. |
| `after` | `string[]` | Canonicalized unlanded dependency IDs or pending lease names. Already-landed dependencies are stripped. |
| `state` | `object` | Serialized `ItemState` tagged enum. On enqueue, always `{"state": "queued"}`. |
| `next_action` | `string` | Watch, replace, and cancel instructions for this `id`. |

#### Conditional Fields

These fields are omitted when unset, `false`, or empty.

| Field | Type | Condition |
| :--- | :--- | :--- |
| `auto_drain_spawned` | `boolean` | Emitted as `true` when auto-drain or `--drain` spawned a detached drain process. |
| `overlaps` | `OverlapWarning[]` | Emitted when one or more in-flight overlaps exist. |
| `base_sha` | `string` | Emitted when submitted from a leased worktree. |
| `lease_id` | `string` | Emitted when submitted from a leased worktree or inherited via `--replaces`. |
| `group` | `string` | Emitted when enrolled in a group via `--group` / `--card` or inherited. |
| `card` | `string` | Compatibility alias emitted alongside `group` with the same value. |
| `origin_session` | `string` | Emitted when a session is set via `--session`, `MQ_SESSION`, or inherited. |
| `task_id` | `string` | Emitted when `--task-id` is non-empty. |

#### Example

```json
{
  "id": "add-cache-9f8e7d6c",
  "slug": "add-cache",
  "sha": "9f8e7d6c5b4a3928171605f4e3d2c1b0a9f8e7d6",
  "ref_name": "refs/mq/queue/add-cache-9f8e7d6c",
  "priority": "normal",
  "after": [],
  "state": {
    "state": "queued"
  },
  "next_action": "Watch `add-cache-9f8e7d6c` with `git mq watch add-cache-9f8e7d6c` (directly or via a watcher subagent/agent); on exit 1 (quarantined), fix the failure card and run `git mq submit --replaces add-cache-9f8e7d6c --wait` (or `git mq cancel add-cache-9f8e7d6c`).",
  "auto_drain_spawned": true,
  "overlaps": [
    {
      "item_id": "fix-parser-a1b2c3d4",
      "state": "testing",
      "files": [
        "src/engine/queue.rs"
      ]
    }
  ],
  "base_sha": "8f3c2a1b4d5e6f708192a3b4c5d6e7f8091a2b3c",
  "lease_id": "add-cache",
  "group": "sprint-12",
  "card": "sprint-12",
  "origin_session": "agent-42",
  "task_id": "TASK-108"
}
```

### Blocking Wait (`git mq submit --wait --json`)

When `--wait` (alias `--watch`) is passed, `cmd_submit` does not emit the immediate enqueue object or any `overlaps` array. It blocks in `wait_for_item` until the item reaches a terminal state:

- **Landed (exit `0`):** Emits the full serialized `QueueItem` JSON (including `state: {"state": "landed"}`, `landed_sha`, `finished_at`, and `verify_secs`).
- **Quarantined (exit `1`):** Prints the raw failure card JSON from `.git/mq/failures/<id>.json` if present. Falls back to the full serialized `QueueItem` JSON (with `state: {"state": "quarantined", "reason": "<reason>"}`) if no failure card file exists.
