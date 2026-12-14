#!/usr/bin/env bash
set -euo pipefail
go build -o "${HOME}/.local/bin/oc" ./cmd/oc
echo "已安装到 ${HOME}/.local/bin/oc"
