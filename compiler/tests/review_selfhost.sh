#!/usr/bin/env bash
# Run from the repository root with a release seed. Keep build outputs isolated.
set -euo pipefail
work=$(mktemp -d)
echo "Bootstrap artifacts in $work"
cc=(gcc -std=c11 -O2 -Wall -Wextra -Werror)
src=selfhost/compiler
mods=("$src/tok_reader.sting" "$src/mini_lex.sting" "$src/codegen.sting")
compiler/target/release/sting "$src/cli.sting" -o "$work/stage1"
"$work/stage1" "$src/cli.sting" "$work/stage2.c" "${mods[@]}"
"${cc[@]}" "$work/stage2.c" -o "$work/stage2"
"$work/stage2" "$src/cli.sting" "$work/stage3.c" "${mods[@]}"
cmp "$work/stage2.c" "$work/stage3.c"
wc -c "$work"/stage{1,2}
wc -lc "$work"/stage{2,3}.c
for test in compiler/tests/stage2_owned.sting compiler/tests/stage2_simd.sting compiler/tests/stage2_traits.sting compiler/tests/stage2_v1.sting compiler/tests/stage2_tuples.sting compiler/tests/stage2_conv.sting examples/mini_lexer.sting; do
    name=$(basename "$test" .sting)
    "$work/stage2" "$test" "$work/$name.c"
    "${cc[@]}" -fno-omit-frame-pointer -no-pie -fsanitize=address,undefined "$work/$name.c" -o "$work/$name"
    ASAN_OPTIONS=detect_leaks=1 UBSAN_OPTIONS=halt_on_error=1 "$work/$name"
    echo "PASS $name"
done

for edit in '/fn scaled(self, k: i32) -> i32 {/,/^    }/d' 's/fn scaled(self, k: i32) -> i32;//' 's/fn get(\&self) -> i32;/fn get(\&mut self) -> i32;/' 's/impl Counter for Acc/impl Acc/' 's/scaled(self, k: i32) -> i32;/scaled(self, k: bool) -> i32;/'; do
    sed "$edit" compiler/tests/stage2_traits.sting > "$work/bad.sting"
    if "$work/stage2" "$work/bad.sting" "$work/bad.c" > "$work/diagnostic" 2>&1; then
        echo "accepted invalid trait fixture $edit"
        exit 1
    fi
    grep -qi trait "$work/diagnostic"
done

test=browser/events_test.sting
compiler/target/release/sting "$test" -o "$work/events-seed"
"$work/events-seed"
"$work/stage2" "$test" "$work/events.c" browser/{dom,html_parse,selector,layout,events}.sting
"${cc[@]}" -fno-omit-frame-pointer -no-pie -fsanitize=address,undefined "$work/events.c" -o "$work/events"
ASAN_OPTIONS=detect_leaks=1 UBSAN_OPTIONS=halt_on_error=1 "$work/events"
echo "PASS events"

if [[ ${1:-} == --corpus ]]; then
    targets=(
      stdlib/*_test.sting
      examples/{arena_bfs,bloom_filter,csv_stats,exact_rat,ini_store,ringbuf,rpn_vm,lru_cache,mini_lexer,linalg3,elf64_hdr,http_req_parse,pe32_hdr,autodiff_jet,token_bucket,kv_wal,backend_middleware,backend_queue,backend_config}.sting
      tools/sting_pkg/sting_pkg_test.sting
      tools/bin_inspect/{x86_dec,audit,elf_syms,formats_test,cfg_test,bindiff_test}.sting
      tools/math_proof/{sting_prover,bigint,linalg,autodiff,sym,adv_math_test}.sting
      browser/{doc_test,layout_test,render_test,b4_test,auto_test,cli}.sting
    )
    failures=0
    for test in "${targets[@]}"; do
        (
        name=$(basename "$test" .sting)
        mods=()
        while read -r mod; do
            mods+=("$(dirname "$test")/$mod.sting")
        done < <(sed -nE 's/^mod ([a-zA-Z0-9_]+);.*/\1/p' "$test")
        echo "Checking $test"
        "$work/stage2" "$test" "$work/$name.c" "${mods[@]}"
        "${cc[@]}" "$work/$name.c" -o "$work/$name" -lm
        case "$name" in
            x86_dec|audit|elf_syms|sting_prover)
                rc=0
                "$work/$name" || rc=$?
                [[ $rc == 1 ]] ;;
            cli)
                echo '<p>Hello</p>' > "$work/input.html"
                "$work/$name" "$work/input.html" snapshot ;;
            *) (cd "$work" && "./$name") ;;
        esac
        echo "PASS $test"
        ) &
        if ! wait $!; then
            echo "FAIL $test"
            failures=$((failures + 1))
        fi
    done
    exit "$failures"
fi
