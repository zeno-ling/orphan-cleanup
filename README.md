# orphan-cleanup

扫描 `$PATH` 下的软链和 systemd user unit，找出指向不存在目标的孤儿条目。

## 用法

```bash
# 只读扫描
orphan-cleanup scan
orphan-cleanup scan --json

# 删除孤儿软链（先预览，确认后才删）
orphan-cleanup remove --dry-run
orphan-cleanup remove --yes
```

## 安装

```bash
uv pip install -e .
```
