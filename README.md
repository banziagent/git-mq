# git-mq

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A git-native merge queue. Thousands of PRs/hr with ~40 ms queue overhead.

- **On your laptop:** Run parallel coding agents in reused worktrees and submit commits with `git mq submit --wait`.
- **With a build cluster:** Run builds and tests across remote workers with a shared build cache.
- **On GitHub:** Sandbox untrusted PRs in disposable Firecracker microVMs and merge from GitHub's Approve and Enable auto-merge buttons.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/flow-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/flow-light.svg">
  <img alt="git-mq workflow: side-by-side command comparison from standard Git (checkout -b, commit, push PR, pull --rebase) to git-mq (wt new + cd, unchanged commit, submit --wait, sync) above a single-host pipeline with agent worktrees, git-mq drain, warm worktree, optional remote build cluster and cache, origin/main atomic push, and <= 2 KB failure cards" src="docs/flow-light.svg" width="1060">
</picture>

## Quick start

```sh
cargo install --git https://github.com/stefanpenner/git-mq   # --no-default-features skips the TUI
cd /path/to/your/repo
git mq init                                                  # writes .mq.toml (auto_drain = true)
git mq hook install                                          # blocks direct pushes to main
```

From any worktree or branch:

```sh
git mq submit --wait          # enqueue and block until landed (exit 0) or quarantined (exit 1)
git mq submit                 # non-blocking enqueue (~50 ms); follow with `git mq watch <id>` for stacks
git mq drain --once --push    # verify next batch, bisect failures, push passing main
git mq impact <refA> [refB]   # show affected/verify targets and whether two refs conflict
git mq stats                  # print throughput, latency buckets, and impact metrics
git mq ui                     # live dashboard
```

After `drain` updates `origin/main`, `git mq sync` rebases linked worktrees onto the new tip and triggers `[hooks] post_land`.

## Live dashboard (`git mq ui`)

The TUI tracks submissions across **Worktrees → Queued → Verifying → Landed**, with quarantined jobs below. A live BEP panel follows the selected job and shows batch progress, cache hits, test attempts, timelines (`t`), and gate output (`L`).

- `1–5` switch views (Dashboard, Queue, Worktrees, Recent, Backlog) and `v` cycles layouts (overview, swimlanes, split).
- `/` filters, `Enter` inspects a job, `B` opens BEP details, and `?` lists all shortcuts.
- Set `GIT_MQ_UI_READ_ONLY=1 git mq ui` to disable mutating actions from the keyboard.

<img alt="Animated demo of git mq ui showing Mission Control Swimlanes stepping across ACTIVE worktrees, VERIFYING batch #42, LANDED commits, OPEN/FAIL items, the Decisions overlay, and toggling to the Classic 2-column view" src="docs/ui-demo.svg" width="974">

## Sandboxed execution (optional)

Builds run locally by default. Set `[executor] kind = "cmd"` to isolate untrusted builds in disposable Firecracker microVMs over `AF_VSOCK` with no network, no host credentials, and a read-only build cache proxy. See [Executor Protocol](docs/executor-protocol.md) and [`examples/firecracker-kvm/`](examples/firecracker-kvm/README.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/firecracker-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/firecracker-light.svg">
  <img alt="Single Linux KVM merge-queue host architecture: agents submit PRs into host /repo/.git refs/mq/queue/*; git-mq drain holds SSH and cache keys on the host, restores fresh ~0.58 s copy-on-write Firecracker MicroVMs over host-local vsock with no eth0, no creds, RO cache, and SIGKILL, optionally dispatches compile and test work to a remote build cluster through a read-only vsock cache proxy (0 B PR cache writes), bisects failures into <= 2 KB cards, pushes passing commits to origin/main, and warms snapshots and remote cache post-merge" src="docs/firecracker-light.svg" width="1060">
</picture>

## GitHub PR integration (WIP, optional)

Local CLI and MCP workflows do not need GitHub. To use `git-mq` with GitHub PRs, run `mq-gh-bridge` to trigger merges from GitHub's **Approve** and **Enable auto-merge** buttons via polling or HMAC-SHA256 webhooks while keeping `git-mq` as the sole writer to `main`. See [`examples/github-bridge/`](examples/github-bridge/README.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/github-bridge-dark.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/github-bridge-light.svg">
  <img alt="git-mq GitHub PR integration diagram showing the 3-piece Ruleset contract, Poll and HMAC-SHA256 Webhook triggers into mq-gh-bridge and git-mq drain, --no-ff CAS push to origin/main, native Merged PR closure, and <= 2 KB failure card posting" src="docs/github-bridge-light.svg" width="1060">
</picture>

## Copy-on-Write worktrees (optional)

On APFS, Btrfs, or ReFS, `git-mq` can use [`git-twig`](https://github.com/leostera/git-twig) for fast copy-on-write worktrees instead of `git worktree add`:

```toml
[worktrees]
backend = "twig" # "git" (default) | "twig" | "auto" (or MQ_WORKTREE_BACKEND)
```

If `git-twig` is not installed or the filesystem does not support CoW, `git-mq` falls back to `git worktree add`.

## Documentation

| Guide | Covers |
|---|---|
| [Agents & Worktrees](docs/agents-and-worktrees.md) | `AGENTS.md` template, MCP (`git mq mcp`), stacked `git mq wt`, warm `pool_size` slots |
| [Failures & Stacks](docs/failures-and-stacks.md) | Bisection, `<= 2 KB` failure card JSON, and `StackOwnership` TTL rules |
| [JSON Cards](docs/cards/README.md) | Quarantined, abandoned worktree, preflight/overlap, sync, claim, and fix card schemas |
| [Configuration & Impact Scoping](docs/configuration.md) | `.mq.toml`, `[impact]` build-graph scoping, `[executor]`, hooks, `queue_sync` |
| [Executor Protocol](docs/executor-protocol.md) | JSON v1 `ExecutorRequestV1` / `ExecutorResponseV1` wire spec and trust-tier attestation |
| [Firecracker KVM Sandbox](examples/firecracker-kvm/README.md) | `mq-fc-executor`, guest `/sbin/init` agent, RBE vsock proxy, live KVM harness |
| [GitHub PR Bridge](examples/github-bridge/README.md) | `mq-gh-bridge`, 3-piece Ruleset contract, poll vs webhook modes, `strategy = "merge"` |

## Formal verification

Lean 4 (`formal/lean/MergeQueue.lean`, zero `sorry`) and 9 TLA+ specs (`formal/tla/`) verify bisect, conservation, truncation, leases, stack ownership, and the executor protocol. Run `./formal/verify.sh` to check both.

## License

MIT. See [LICENSE](LICENSE).
