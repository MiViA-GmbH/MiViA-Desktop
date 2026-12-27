#!/usr/bin/env bash
set -euo pipefail
sums="$(pwd)/scripts/ci/tools.sha256"
version="$(sed -n 's|^# oasdiff/oasdiff v||p' "$sums")"
file="oasdiff_${version}_linux_amd64.tar.gz"
dir="$(mktemp -d)"
curl -sSfL -o "$dir/$file" "https://github.com/oasdiff/oasdiff/releases/download/v${version}/${file}"
grep " ${file}\$" "$sums" | (cd "$dir" && sha256sum -c -)
tar -xzf "$dir/$file" -C "$dir" oasdiff
mkdir -p "$HOME/.local/bin"
install -m 0755 "$dir/oasdiff" "$HOME/.local/bin/oasdiff"
echo "$HOME/.local/bin" >> "$GITHUB_PATH"
