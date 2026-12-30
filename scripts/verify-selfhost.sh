#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
STING="$ROOT/compiler/target/release/sting"
WORK="/tmp/sting-selfhost-verify"

if [ ! -x "$STING" ]; then
    echo "Building release sting binary..."
    (cd "$ROOT/compiler" && cargo build --release)
fi

rm -rf "$WORK"
mkdir -p "$WORK"
cp "$ROOT/selfhost/lexer/ops.sting" "$ROOT/selfhost/lexer/lexer.sting" "$WORK/"
cp "$ROOT/selfhost/compiler/tok_reader.sting" "$ROOT/selfhost/compiler/mini_lex.sting" "$ROOT/selfhost/compiler/codegen.sting" "$WORK/"

run_stage1() {
    local name="$1"
    local src="$2"
    local toks="$WORK/$name.toks"
    local out_c="$WORK/$name.c"
    local bin="$WORK/${name}_bin"

    python3 -c '
import sys
tmpl, out, pairs = sys.argv[1], sys.argv[2], sys.argv[3:]
text = open(tmpl, "r", encoding="utf-8").read()
for i in range(0, len(pairs), 2):
    text = text.replace(pairs[i], pairs[i + 1])
open(out, "w", encoding="utf-8").write(text)
' "$ROOT/selfhost/lexer/driver.tmpl.sting" "$WORK/lex_$name.sting" __IN__ "$src" __OUT__ "$toks"

    "$STING" "$WORK/lex_$name.sting" -o "$WORK/lex_$name"
    "$WORK/lex_$name"

    python3 -c '
import sys
tmpl, out, pairs = sys.argv[1], sys.argv[2], sys.argv[3:]
text = open(tmpl, "r", encoding="utf-8").read()
for i in range(0, len(pairs), 2):
    text = text.replace(pairs[i], pairs[i + 1])
open(out, "w", encoding="utf-8").write(text)
' "$ROOT/selfhost/compiler/driver.tmpl.sting" "$WORK/cc_$name.sting" __SRC__ "$src" __TOKS__ "$toks" __OUT_C__ "$out_c"

    "$STING" "$WORK/cc_$name.sting" -o "$WORK/cc_$name"
    "$WORK/cc_$name"

    cc -std=c11 -Wall -Wextra "$out_c" -o "$bin"
    "$bin"
    echo "PASS: Stage 1 self-host compiled & ran $name (exit 0)"
}

run_stage1 smoke "$ROOT/examples/selfhost_smoke.sting"
run_stage1 corpus "$ROOT/examples/selfhost_corpus.sting"
