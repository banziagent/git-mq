use serde::{Deserialize, Serialize};

use crate::core::state::QuarantineReason;

/// Strict serialized JSON size limit for every failure card (2048 bytes).
pub const MAX_FAILURE_JSON_BYTES: usize = 2048;

/// Card kind for quarantined MQ failures.
pub const CARD_KIND_QUARANTINED: &str = "quarantined";
/// Card kind for abandoned leased or scanned worktrees.
pub const CARD_KIND_ABANDONED_WORKTREE: &str = "abandoned_worktree";

fn default_card_kind() -> String {
    CARD_KIND_QUARANTINED.into()
}

/// Fixed-schema v1 failure / claimable worktree card designed for zero-noise agent handoff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailureReport {
    pub schema_version: u32,
    #[serde(default = "default_card_kind")]
    pub kind: String,
    pub item_id: String,
    pub slug: String,
    pub sha: String,
    pub base_sha: String,
    pub reason: QuarantineReason,
    pub gate: String,
    pub exit_code: Option<i32>,
    pub summary: String,
    pub tail: String,
    pub retry_command: String,
    pub next_action: String,
    pub log_path: String,
    pub failed_ref: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub submitted_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deps: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependents: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commits: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_stat: Option<String>,
    pub timestamp: u64,
    /// Accountable owner of a quarantined item (`formal/tla/StackOwnership.tla`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// Owner window end (unix secs); afterwards waiters blocked on the item reap it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_expires_at: Option<u64>,
    /// Queued items held (blocked) behind this failure.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<String>,
    /// Structured list of conflicting file paths (for `rebase_conflict`). Never truncated mid-path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicted_files: Vec<String>,
}

/// Truncate `s` to at most `max_bytes` on a valid UTF-8 character boundary.
/// 1:1 mirror of `GitMq.truncateUtf8` in `formal/lean/MergeQueue.lean`.
pub fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let next = out.len() + ch.len_utf8();
        if next <= max_bytes {
            out.push(ch);
        } else {
            break;
        }
    }
    out
}

/// Keep the trailing UTF-8 bytes of `s` within `max_bytes` on a valid character boundary.
pub fn tail_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let start = s.len().saturating_sub(max_bytes);
    let mut idx = start;
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    s[idx..].to_string()
}

impl FailureReport {
    /// Serialize the failure/claimable card as compact JSON guaranteed `<= MAX_FAILURE_JSON_BYTES` (2048 bytes).
    pub fn to_bounded_json(&self) -> String {
        let mut report = self.clone();
        report.schema_version = 1;
        if report.kind.is_empty() {
            report.kind = default_card_kind();
        }

        // First cap long free-text fields generously, keeping next_action untruncated unless
        // even a stripped card exceeds MAX_FAILURE_JSON_BYTES.
        // Tuple: (summary_lim, tail_lim, action_lim, diff_stat_lim, max_commits, commit_line_lim, max_conflicted_files)
        const MAX_CONFLICTED_FILES_BYTES: usize = 384;
        let budgets: &[(usize, usize, usize, usize, usize, usize, usize)] = &[
            (280, 900, usize::MAX, 320, 8, 80, 8),
            (200, 600, usize::MAX, 220, 6, 72, 8),
            (160, 350, usize::MAX, 160, 5, 64, 6),
            (120, 180, usize::MAX, 120, 4, 56, 4),
            (96, 80, usize::MAX, 80, 3, 48, 2),
            (64, 0, usize::MAX, 48, 2, 40, 0),
            (48, 0, usize::MAX, 0, 0, 0, 0),
            (32, 0, 96, 0, 0, 0, 0),
        ];

        report.conflicted_files =
            bounded_complete_paths(&self.conflicted_files, 8, MAX_CONFLICTED_FILES_BYTES);
        let mut json = Vec::with_capacity(MAX_FAILURE_JSON_BYTES);
        for &(sum_lim, tail_lim, act_lim, diff_lim, max_commits, commit_lim, max_cfiles) in budgets {
            // All budgets shrink monotonically, so each pass can reuse the previous fields.
            report
                .summary
                .truncate(report.summary.floor_char_boundary(sum_lim));
            let start = report.tail.len().saturating_sub(tail_lim);
            report.tail.drain(..report.tail.ceil_char_boundary(start));
            report
                .next_action
                .truncate(report.next_action.floor_char_boundary(act_lim));
            if diff_lim == 0 {
                report.diff_stat = None;
            } else if let Some(diff) = &mut report.diff_stat {
                diff.truncate(diff.floor_char_boundary(diff_lim));
            }
            report.commits.truncate(max_commits);
            for commit in &mut report.commits {
                commit.truncate(commit.floor_char_boundary(commit_lim));
            }
            report.conflicted_files.truncate(max_cfiles);
            json.clear();
            if serde_json::to_writer(&mut json, &report).is_ok()
                && json.len() <= MAX_FAILURE_JSON_BYTES
            {
                if let Ok(card) = String::from_utf8(json) {
                    return card;
                }
                break;
            }
        }

        // Extreme fallback if paths/IDs themselves are huge: trim all string fields proportionally.
        report.tail.clear();
        report.diff_stat = None;
        report.commits.clear();
        report.conflicted_files.clear();
        report.deps.truncate(4);
        report.dependents.truncate(4);
        report.blocked.truncate(4);
        report.summary = truncate_utf8(&self.summary, 48);
        report.next_action = truncate_utf8(&self.next_action, 48);
        report.retry_command = truncate_utf8(&self.retry_command, 160);
        report.log_path = truncate_utf8(&self.log_path, 160);
        report.failed_ref = truncate_utf8(&self.failed_ref, 120);
        report.item_id = truncate_utf8(&self.item_id, 64);
        report.slug = truncate_utf8(&self.slug, 64);
        report.gate = truncate_utf8(&self.gate, 48);
        report.submitted_by = self.submitted_by.as_deref().map(|s| truncate_utf8(s, 64));
        report.owner = self.owner.as_deref().map(|s| truncate_utf8(s, 64));
        report.session = self.session.as_deref().map(|s| truncate_utf8(s, 160));
        report.origin_session = self.origin_session.as_deref().map(|s| truncate_utf8(s, 160));
        report.worktree_path = self.worktree_path.as_deref().map(|s| truncate_utf8(s, 160));
        report.branch = self.branch.as_deref().map(|s| truncate_utf8(s, 64));
        report.lease_id = self.lease_id.as_deref().map(|s| truncate_utf8(s, 64));
        if let Ok(json) = serde_json::to_string(&report) {
            if json.len() <= MAX_FAILURE_JSON_BYTES {
                return json;
            }
        }
        report.deps.clear();
        report.dependents.clear();
        report.blocked.clear();
        if let Ok(json) = serde_json::to_string(&report) {
            if json.len() <= MAX_FAILURE_JSON_BYTES {
                return json;
            }
        }
        // Guaranteed-valid minimal fallback that always fits within MAX_FAILURE_JSON_BYTES
        // even under worst-case JSON escaping.
        let minimal = FailureReport {
            schema_version: 1,
            kind: if self.kind.is_empty() {
                default_card_kind()
            } else {
                truncate_utf8(&self.kind, 32)
            },
            item_id: truncate_utf8(&self.item_id, 64),
            slug: truncate_utf8(&self.slug, 64),
            sha: truncate_utf8(&self.sha, 40),
            base_sha: truncate_utf8(&self.base_sha, 40),
            reason: self.reason,
            gate: truncate_utf8(&self.gate, 32),
            exit_code: self.exit_code,
            summary: "failure report truncated".into(),
            tail: String::new(),
            retry_command: String::new(),
            next_action: String::new(),
            log_path: String::new(),
            failed_ref: String::new(),
            submitted_by: None,
            session: None,
            origin_session: None,
            worktree_path: None,
            branch: None,
            lease_id: None,
            deps: Vec::new(),
            dependents: Vec::new(),
            commits: Vec::new(),
            diff_stat: None,
            timestamp: self.timestamp,
            owner: None,
            owner_expires_at: self.owner_expires_at,
            blocked: Vec::new(),
            conflicted_files: Vec::new(),
        };
        serde_json::to_string(&minimal)
            .ok()
            .filter(|j| j.len() <= MAX_FAILURE_JSON_BYTES)
            .unwrap_or_else(|| {
                r#"{"schema_version":1,"kind":"quarantined","item_id":"","slug":"","sha":"","base_sha":"","reason":"unknown","gate":"","exit_code":null,"summary":"failure report truncated","tail":"","retry_command":"","next_action":"","log_path":"","failed_ref":"","timestamp":0}"#.into()
            })
    }
}

/// Keep complete file paths up to `max_items` and within `max_json_bytes` of serialized JSON.
/// Never truncates an individual path string.
fn bounded_complete_paths(paths: &[String], max_items: usize, max_json_bytes: usize) -> Vec<String> {
    if max_items == 0 || paths.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut bytes = 2usize; // "[]"
    for path in paths.iter().take(max_items) {
        let encoded_len = serde_json::to_string(path).map(|s| s.len()).unwrap_or(path.len() + 2);
        let sep = if out.is_empty() { 0 } else { 1 };
        if bytes + sep + encoded_len > max_json_bytes {
            break;
        }
        bytes += sep + encoded_len;
        out.push(path.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_utf8_respects_multibyte_boundaries() {
        let s = "hello 🚀 世界 café";
        for max in 0..=s.len() + 4 {
            let t = truncate_utf8(s, max);
            assert!(t.len() <= max);
            assert!(s.starts_with(&t));
        }
    }

    #[test]
    fn failure_json_never_exceeds_2048_bytes() {
        let long_session = format!(
            "conversation://{}",
            "7d972308-18a9-428c-8624-de22973849e3-extra-url-segment-for-uri-length-check"
        );
        let huge = FailureReport {
            schema_version: 1,
            kind: CARD_KIND_QUARANTINED.into(),
            item_id: "item-001".into(),
            slug: "fix-auth".into(),
            sha: "0123456789abcdef0123456789abcdef01234567".into(),
            base_sha: "fedcba9876543210fedcba9876543210fedcba98".into(),
            reason: QuarantineReason::GateFailed,
            gate: "test".into(),
            exit_code: Some(1),
            summary: "💥 ".repeat(500),
            tail: "error line 🚀\n".repeat(1000),
            retry_command: "git checkout -B fix-auth 01234567 && git rebase fedcba98 && git mq submit --name fix-auth".into(),
            next_action: "Fix the failing gate and re-submit.".into(),
            log_path: "/tmp/very/long/log/path.log".into(),
            failed_ref: "refs/mq/failed/item-001".into(),
            submitted_by: Some("worker-1".into()),
            session: Some(long_session.clone()),
            origin_session: Some(long_session.clone()),
            worktree_path: Some("/repo/.worktrees/fix-auth".into()),
            branch: Some("wt/fix-auth".into()),
            lease_id: Some("fix-auth".into()),
            deps: vec!["base-auth".into()],
            dependents: vec!["ui-auth".into()],
            commits: (0..20).map(|i| format!("deadbee commit number {i} with long description")).collect(),
            diff_stat: Some("src/auth.rs | 100 ++++\n".repeat(40)),
            timestamp: 1_700_000_000,
            owner: None,
            owner_expires_at: None,
            blocked: Vec::new(),
            conflicted_files: Vec::new(),
        };
        let json = huge.to_bounded_json();
        assert!(json.len() <= MAX_FAILURE_JSON_BYTES, "len was {}", json.len());
        let parsed: FailureReport = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed.schema_version, 1);
        assert_eq!(parsed.kind, CARD_KIND_QUARANTINED);
        assert_eq!(parsed.item_id, "item-001");
        assert_eq!(parsed.session.as_deref(), Some(long_session.as_str()));
        assert_eq!(parsed.origin_session.as_deref(), Some(long_session.as_str()));
    }

    #[test]
    fn next_action_stays_untruncated_when_tail_can_absorb_budget() {
        let long_action = "Run `git mq claim wt-port-codex-compiler --owner <agent>`, resume in /Users/example/src/repo/.worktrees/port-codex-compiler, and run `git mq submit --wait` (or `git mq wt rm port-codex-compiler --archive`).";
        assert!(long_action.len() > 180);
        let card = FailureReport {
            schema_version: 1,
            kind: CARD_KIND_ABANDONED_WORKTREE.into(),
            item_id: "wt-port-codex-compiler".into(),
            slug: "port-codex-compiler".into(),
            sha: "0123456789abcdef".into(),
            base_sha: "fedcba9876543210".into(),
            reason: QuarantineReason::Abandoned,
            gate: "worktree".into(),
            exit_code: None,
            summary: "lease expired with unlanded work".into(),
            tail: "log line\n".repeat(400),
            retry_command: "cd /repo/.worktrees/port-codex-compiler && git mq submit".into(),
            next_action: long_action.into(),
            log_path: "/repo/.git/mq/logs/wt.log".into(),
            failed_ref: "refs/mq/failed/wt-port-codex-compiler".into(),
            submitted_by: None,
            session: None,
            origin_session: None,
            worktree_path: Some("/repo/.worktrees/port-codex-compiler".into()),
            branch: Some("wt/port-codex-compiler".into()),
            lease_id: Some("port-codex-compiler".into()),
            deps: Vec::new(),
            dependents: Vec::new(),
            commits: Vec::new(),
            diff_stat: None,
            timestamp: 1_700_000_000,
            owner: None,
            owner_expires_at: None,
            blocked: Vec::new(),
            conflicted_files: Vec::new(),
        };
        let json = card.to_bounded_json();
        assert!(json.len() <= MAX_FAILURE_JSON_BYTES);
        let parsed: FailureReport = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed.next_action, long_action);
    }

    #[test]
    fn conflicted_files_never_truncated_mid_path_and_strict_2kb_enforced_under_escaping() {
        let paths: Vec<String> = (0..12)
            .map(|i| format!("src/engine/very_long_module_name_{i}/file_{i}.rs"))
            .collect();
        let card = FailureReport {
            schema_version: 1,
            kind: CARD_KIND_QUARANTINED.into(),
            item_id: "item-conflict".into(),
            slug: "item-conflict".into(),
            sha: "0123456789abcdef0123456789abcdef01234567".into(),
            base_sha: "fedcba9876543210fedcba9876543210fedcba98".into(),
            reason: QuarantineReason::RebaseConflict,
            gate: "rebase".into(),
            exit_code: None,
            summary: "rebase conflict in 12 files".into(),
            tail: String::new(),
            retry_command: "git mq sync && git mq submit --replaces item-conflict --wait".into(),
            next_action: "Resolve the rebase conflict.".into(),
            log_path: String::new(),
            failed_ref: "refs/mq/failed/item-conflict".into(),
            submitted_by: None,
            session: None,
            origin_session: None,
            worktree_path: None,
            branch: None,
            lease_id: None,
            deps: Vec::new(),
            dependents: Vec::new(),
            commits: Vec::new(),
            diff_stat: None,
            timestamp: 1_700_000_000,
            owner: Some("agent".into()),
            owner_expires_at: Some(1_700_001_800),
            blocked: Vec::new(),
            conflicted_files: paths.clone(),
        };
        let json = card.to_bounded_json();
        assert!(json.len() <= MAX_FAILURE_JSON_BYTES);
        let parsed: FailureReport = serde_json::from_str(&json).expect("valid json");
        assert!(!parsed.conflicted_files.is_empty());
        assert!(parsed.conflicted_files.len() <= 8);
        for p in &parsed.conflicted_files {
            assert!(paths.contains(p), "path was truncated or altered: {p}");
        }

        // Worst-case escaping + unbounded owner must still fit <= 2048 bytes and deserialize cleanly.
        let escaped = "\x01\"\\".repeat(200);
        let hostile = FailureReport {
            owner: Some(escaped.clone()),
            submitted_by: Some(escaped.clone()),
            session: Some(escaped.clone()),
            origin_session: Some(escaped.clone()),
            worktree_path: Some(escaped.clone()),
            retry_command: escaped.clone(),
            log_path: escaped.clone(),
            failed_ref: escaped.clone(),
            ..card
        };
        let json = hostile.to_bounded_json();
        assert!(json.len() <= MAX_FAILURE_JSON_BYTES, "len was {}", json.len());
        let parsed: FailureReport = serde_json::from_str(&json).expect("valid json");
        assert_eq!(parsed.schema_version, 1);
    }
}
