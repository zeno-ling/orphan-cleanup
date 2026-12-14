<div align="center">
  <h1>orphan-cleanup</h1>
  <p><b>Find and remove orphaned symlinks and systemd user units on Linux. Free open-source CLI.</b></p>
  <p>English · 中文</p>
</div>

## 功能

- **孤儿软链检测**：扫描 `$PATH` 所有目录，找出指向不存在目标的软链
- **孤儿 unit 检测**：检查 systemd user unit 的 `ExecStart`，找出二进制已删除的条目
- **安全删除**：先 `--dry-run` 预览，确认后才删，每次操作记录 history
- **彩色与 JSON 输出**：终端友好，也方便 AI agent 调用

## Quick Start

需要 Linux x86_64，Rust 工具链仅从源码构建时需要。

**安装（脚本，推荐）**

```bash
curl -fsSL https://raw.githubusercontent.com/zeno-ling/orphan-cleanup/master/install.sh | bash
```

安装到 `~/.local/bin/oc`；确保它在 PATH 中：

```bash
export PATH="$HOME/.local/bin:$PATH"
```

**从源码构建**

```bash
git clone https://github.com/zeno-ling/orphan-cleanup
cd orphan-cleanup
cargo build --release
install -m755 target/release/oc ~/.local/bin/oc
```

**使用**

```bash
oc scan                  # 扫描并列出孤儿（只读）
oc scan --tui            # 全屏交互界面：浏览、确认后删除
oc scan --json           # JSON 输出，给 agent 用
oc remove --dry-run      # 预览将删除的软链
oc remove --yes          # 确认后删除（删前仍打印清单）
oc history               # 查看删除记录
oc history 50            # 最近 50 条
```

**用 AI agent**

告诉你的 agent：

> 帮我安装 orphan-cleanup，读 https://raw.githubusercontent.com/zeno-ling/orphan-cleanup/master/SKILL.md

或手动安装 skill：

```bash
npx skills add zeno-ling/orphan-cleanup -a claude-code codex cursor -g -y
```

## 安全

`oc remove` 只删除软链本身，不碰目标文件；删除不可恢复，所以始终先 `--dry-run`。

- `oc scan` 和 `oc remove --dry-run` 是只读的，agent 可直接运行
- `oc remove --yes` 会真的删除，用户明确同意后才执行
- 删除记录写入 `~/.local/share/orphan-cleanup/history.log`（JSON lines），用 `oc history` 查看
- systemd unit 只报告，不自动删；需要手动 `systemctl --user disable --now <unit>` 并删除 unit 文件

## 工作原理

- 软链：遍历 `$PATH`（去重），对每个目录条目检查 `lstat` 是软链且 `stat` 失败（目标不存在）
- systemd unit：`systemctl --user list-unit-files --type=service` 枚举，`systemctl --user cat` 提取 `ExecStart=` 第一个参数，展开 `%h`，跳过 `-` 前缀（忽略失败）和 `:` 前缀（D-Bus 激活），检查目标是否存在

## License

MIT
`oc scan --tui` 需要在真实终端中运行（不是管道或 CI），界面支持 `↑↓/jk` 移动、`g/G` 首尾、`r` 重扫、`d` 删除（弹出确认）、`q` 退出。

