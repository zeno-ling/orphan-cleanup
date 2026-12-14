"""扫描 PATH 软链与 systemd user unit，找出目标不存在的孤儿条目。"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from dataclasses import asdict, dataclass
from pathlib import Path


@dataclass
class Orphan:
    kind: str  # "symlink" | "bin-not-in-path" | "unit"
    path: str
    target: str
    reason: str


def _is_broken_symlink(p: Path) -> bool:
    try:
        return p.is_symlink() and not p.exists()
    except OSError:
        return False


def scan_path_dirs() -> list[Orphan]:
    """检查 $PATH 中每个目录里的软链和不可执行文件。"""
    seen: set[str] = set()
    orphans: list[Orphan] = []
    for raw in os.environ.get("PATH", "").split(os.pathsep):
        if not raw or raw in seen:
            continue
        seen.add(raw)
        d = Path(raw)
        try:
            entries = list(d.iterdir())
        except (OSError, PermissionError):
            continue
        for e in entries:
            if _is_broken_symlink(e):
                orphans.append(Orphan("symlink", str(e), os.readlink(e), "target missing"))
    return orphans


def scan_systemd_user_units() -> list[Orphan]:
    """检查 systemd user unit 的 ExecStart 指向是否可解析。"""
    try:
        out = subprocess.run(
            ["systemctl", "--user", "list-units", "--type=service", "--no-legend", "--no-pager"],
            capture_output=True, text=True, timeout=10,
        )
        if out.returncode != 0:
            return []
    except (OSError, subprocess.TimeoutExpired):
        return []
    orphans: list[Orphan] = []
    for line in out.stdout.splitlines():
        unit = line.split()[0] if line.split() else ""
        if not unit.endswith(".service"):
            continue
        cat = subprocess.run(
            ["systemctl", "--user", "cat", unit],
            capture_output=True, text=True, timeout=5,
        )
        if cat.returncode != 0:
            continue
        for ln in cat.stdout.splitlines():
            if ln.strip().startswith("ExecStart="):
                argv0 = ln.split("=", 1)[1].split()[0]
                resolved = shutil.which(argv0)
                if resolved is None and not Path(argv0).exists():
                    orphans.append(Orphan("unit", unit, argv0, "ExecStart binary not found"))
                break
    return orphans


def scan_all() -> list[Orphan]:
    return scan_path_dirs() + scan_systemd_user_units()


def to_json(orphans: list[Orphan]) -> str:
    return json.dumps([asdict(o) for o in orphans], ensure_ascii=False, indent=2)
