#!/bin/bash
# orphan-cleanup 安装脚本：从 GitHub Release 下载 Linux amd64 二进制
set -euo pipefail

if [[ "${EUID:-0}" -eq 0 ]]; then
  echo "请以普通用户运行，不要用 sudo" >&2
  exit 1
fi

REPO="zeno-ling/orphan-cleanup"
PREFIX="${1:-$HOME/.local/bin}"
mkdir -p "$PREFIX"

ARCH=$(uname -m)
if [[ "$ARCH" != "x86_64" ]]; then
  echo "当前仅支持 x86_64 Linux，检测到 $ARCH" >&2
  exit 1
fi

TAG="${2:-latest}"
if [[ "$TAG" == "latest" ]]; then
  URL="https://v6.gh-proxy.org/https://github.com/$REPO/releases/latest/download/orphan-cleanup-linux-amd64"
  SUMS_URL="https://v6.gh-proxy.org/https://github.com/$REPO/releases/latest/download/SHA256SUMS"
else
  URL="https://v6.gh-proxy.org/https://github.com/$REPO/releases/download/$TAG/orphan-cleanup-linux-amd64"
  SUMS_URL="https://v6.gh-proxy.org/https://github.com/$REPO/releases/download/$TAG/SHA256SUMS"
fi

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

echo "下载 $URL"
curl -fsSL "$URL" -o "$TMP/oc"
if curl -fsSL "$SUMS_URL" -o "$TMP/SHA256SUMS" 2>/dev/null; then
  (cd "$TMP" && sed 's| orphan-cleanup-linux-amd64| oc|' SHA256SUMS | sha256sum -c -) || { echo "校验失败" >&2; exit 1; }
else
  echo "未找到 SHA256SUMS，跳过校验"
fi

install -m 755 "$TMP/oc" "$PREFIX/oc"
echo "已安装到 $PREFIX/oc"
echo "确保 $PREFIX 在 PATH 中：export PATH=\"$PREFIX:\$PATH\""
