---
name: orphan-cleanup
description: "Drive the orphan-cleanup CLI (`oc`) on Linux: find orphaned symlinks in $PATH and broken systemd user units, preview and remove dead symlinks, and review removal history. Use before running any `oc` command. Not for editing orphan-cleanup source code."
when_to_use: "软链失效, PATH 里有坏命令, 孤儿软链, 清理坏链接, systemd user unit 起不来, ExecStart 找不到, 服务器卸载软件后残留, broken symlink, orphan symlink, dead link, PATH cleanup, systemd user unit missing binary, oc scan, orphan-cleanup"
license: MIT
compatibility: "Needs the orphan-cleanup CLI (`oc`) on Linux x86_64; macOS/Windows not supported."
metadata:
  homepage: https://github.com/zeno-ling/orphan-cleanup
---

# orphan-cleanup

orphan-cleanup (`oc`) is a Linux CLI that finds entries whose target is missing:

1. **Orphaned symlinks** in any `$PATH` directory (e.g. a binary was uninstalled but its `/usr/bin` symlink survived).
2. **Broken systemd user units** whose `ExecStart` points to a binary that no longer exists.

It deletes real symlinks. Inspect first, preview before every removal, and let the user decide. Nothing is removed without the user seeing and approving the preview.

## Rules

1. **Read before changing.** `oc scan` and `oc scan --json` are safe to run any time. `oc history` is read-only.
   `oc scan --tui` opens a full-screen interface and needs an interactive terminal, so an agent should not launch it; hand that command to the user instead.
2. **Preview before every removal.** Run `oc remove --dry-run` and summarize what will be deleted. Only symlinks are removable; units are report-only.
3. **Get explicit consent.** `oc remove --yes` deletes immediately. Ask in conversation after showing the preview ("这些软链看着碍眼" 不算同意). Consent covers only what was previewed.
4. **Deletions are permanent.** No Trash, no undo. The history log records what was removed but does not restore anything.
5. **Never widen scope.** `oc remove` only deletes symlinks found by `oc scan`. Never `rm` a unit file or suggest `rm` for paths oc did not report.
6. **Units are not removable by oc.** For a broken unit, hand the user `systemctl --user disable --now <unit>` plus deleting the unit file; never do it yourself without consent.
7. **Stay out of personal files.** Answer from oc's output and history only. Do not follow symlink targets or search beyond PATH directories.
8. **NO_COLOR.** Output honors `NO_COLOR`; JSON mode (`--json`) never colorizes.

## Command routing

| User asks | Read first | Then |
|---|---|---|
| "PATH 里有个坏命令" | `oc scan` | Report the entry; offer `oc remove --dry-run` |
| "清理坏软链" | `oc scan` | `oc remove --dry-run` → consent → `oc remove --yes` |
| "这个 systemd 服务起不来" | `oc scan` (look for `unit` kind) | Report ExecStart target; give the user the disable command |
| "删过什么" | `oc history [n]` | Read the JSON lines log; no match means no record |
| "有没有坏东西" | `oc scan --json` | Summarize counts and kinds |

## JSON surface

`oc scan --json` returns an array of `{kind, path, target, reason}` where `kind` is `"symlink"` or `"unit"`, `path` is the symlink location or unit name, `target` is the missing binary, `reason` is `"target missing"` or `"ExecStart binary not found"`.

`oc history` reads `~/.local/share/orphan-cleanup/history.log` (JSON lines) with `{time, action, orphans[]}`.

## Gotchas

- Requires Linux x86_64 and `systemctl --user` for the unit scan; on systems without a user bus the unit scan silently returns nothing.
- `oc remove` re-scans at run time; the dry-run list is a snapshot, so a run may differ slightly.
- Only symlinks are removed. A `unit` entry in the output can never be deleted by `oc`.
- When consent is given for the exact previewed list, run `oc remove --yes` from the agent; otherwise hand the command to the user's terminal.
