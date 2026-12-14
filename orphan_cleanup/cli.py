"""命令行入口：scan 只读，remove 需 --dry-run 确认后才删除。"""

from __future__ import annotations

import argparse
import json
import os
import sys
from pathlib import Path

from .scanner import Orphan, scan_all, to_json


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="orphan-cleanup")
    sub = ap.add_subparsers(dest="cmd", required=True)
    scan_p = sub.add_parser("scan", help="只读扫描")
    remove_p = sub.add_parser("remove", help="删除孤儿软链")
    remove_p.add_argument("--dry-run", action="store_true", help="只显示将删什么")
    remove_p.add_argument("--yes", action="store_true", help="跳过交互确认")
    scan_p.add_argument("--json", action="store_true", dest="as_json", help="输出 JSON")
    args = ap.parse_args(argv)

    orphans = scan_all()
    if args.cmd == "scan":
        if args.as_json:
            print(to_json(orphans))
        else:
            for o in orphans:
                print(f"{o.kind:<15} {o.path}  ->  {o.target}  ({o.reason})")
            print(f"\n共 {len(orphans)} 条孤儿", file=sys.stderr)
        return 0

    links = [o for o in orphans if o.kind == "symlink"]
    if not links:
        print("没有可删除的孤儿软链", file=sys.stderr)
        return 0
    if args.dry_run:
        print("将删除以下软链：")
        for o in links:
            print(f"  {o.path}  ->  {o.target}")
        return 0
    print("将删除以下软链：")
    for o in links:
        print(f"  {o.path}  ->  {o.target}")
    if not args.yes:
        confirm = input("输入 yes 确认删除，其他键取消: ").strip().lower()
        if confirm != "yes":
            print("已取消", file=sys.stderr)
            return 1
    for o in links:
        try:
            os.unlink(o.path)
            print(f"已删除 {o.path}")
        except OSError as e:
            print(f"删除失败 {o.path}: {e}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
