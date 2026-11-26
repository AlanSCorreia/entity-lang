#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

golden_dir="crates/entity-lang/tests/golden"
tmp_root="${TMPDIR:-/tmp}"
tmpdir="$(mktemp -d "$tmp_root/entity-lang-golden.XXXXXX")"
trap 'rm -rf "$tmpdir"' EXIT

for file in core.edl theme.esl bandit.ebl; do
    tmp="$tmpdir/$file"
    cp "$golden_dir/$file" "$tmp"
    cargo run -q -p entity-lang --bin entity-lang-fmt -- "$tmp"
    cp "$tmp" "$golden_dir/$file.golden"
done

echo "golden atualizado em $golden_dir"
