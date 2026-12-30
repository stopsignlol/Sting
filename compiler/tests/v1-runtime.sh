#!/usr/bin/env bash
# Run from repository root. Capture the exact hosted translation unit.
set -euo pipefail
work=$(mktemp -d)
export CAPTURE="$work/ws.c"
# Each handle owns one allocation, with multiple live chains per bucket.
python3 - "$work/slots.sting" <<'PY'
import sys
with open(sys.argv[1], "w") as out:
    print("fn work(n:i32)->i32 {", file=out)
    for i in range(300):
        print(f"let b{i} = buf_new(1); assert(buf_push(b{i}, n) == 0);",file=out)
    for i in range(300):
        print(f"assert(buf_get(b{i},0) == n); assert(buf_free(b{i}) == 0); assert(buf_len(b{i}) == -1);",file=out)
    print("return 0; } fn main()->i32 { let a = spawn work(1); let b = spawn work(2); return join(a) + join(b); }",file=out)
PY
cat > "$work/cc" <<'CC'
#!/usr/bin/env bash
for arg in "$@"; do
    case "$arg" in *.c) cp "$arg" "$CAPTURE";; esac
done
exec gcc "$@"
CC
chmod +x "$work/cc"
for source in examples/ws_tcp_echo.sting "$work/slots.sting" examples/v1.sting; do
echo "Checking $source"
PATH="$work:$PATH" "$1" "$source" -o "$work/ws"
"$work/ws"
for san in address,undefined thread; do
    if [[ $source == examples/v1.sting && $san == thread ]]; then continue; fi
    gcc -std=c11 -O2 -Wall -Wextra -Werror -pthread -fno-omit-frame-pointer -no-pie -fsanitize="$san" "$CAPTURE" -o "$work/probe"
    runner=()
    if [[ $san == thread ]] && setarch "$(uname -m)" -R true 2>/dev/null; then
        runner=(setarch "$(uname -m)" -R)
    fi
    for attempt in {1..50}; do
        rc=0
        ASAN_OPTIONS=detect_leaks=1 UBSAN_OPTIONS=halt_on_error=1 TSAN_OPTIONS=halt_on_error=1 "${runner[@]}" "$work/probe" 2>"$work/errors" || rc=$?
        if [[ $san == thread ]] && grep -q 'unexpected memory mapping' "$work/errors"; then continue; fi
        break
    done
    cat "$work/errors"
    [[ $rc == 0 && ! -s "$work/errors" ]]
    echo "PASS $san"
done
done
