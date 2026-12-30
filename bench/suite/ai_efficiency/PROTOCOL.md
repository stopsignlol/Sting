# AI-Agent Engineering Efficiency Benchmark Protocol (`v1.0`)

This document specifies a rigorous, reproducible benchmark comparing **Sting vs Rust** (and future Sting compiler revisions) on realistic AI-agent software engineering tasks — not just single-file source size.

> Static token counts are measured deterministically by [`attribute_tokens.py`](attribute_tokens.py) using `tiktoken` (`o200k_base` & `cl100k_base`). Runtime agent metrics are collected in isolated sandboxes under the exact rules below.

---

## 1. Metric Definitions (9 Primary Metrics)

Every metric is recorded **per `(language, task_id, model_id, run_index)`** tuple.

| # | Metric | Exact Definition | Unit | Direction |
|---|---|---|---|---|
| 1 | **Code comprehension tokens** | Sum of `o200k_base` tokens of all target source files read by the agent before its first edit (`read_file`, `cat`, `rg` outputs matching project source). | tokens | Lower is better |
| 2 | **Dependency context tokens** | Sum of `o200k_base` tokens of all *non-target* files/interfaces the agent must read to complete the task correctly: `Cargo.toml`, stdlib docs/signatures, helper modules, sibling files, or error-type definitions. (For self-contained Sting single-file tasks, report `0` explicitly; for imported `std::binary` or `Cargo.toml`, include exact read tokens.) | tokens | Lower is better |
| 3 | **Modification tokens** | `o200k_base` tokens of the unified diff emitted by the agent (or total replacement payload written across all edit tool calls; report both **diff tokens** and **emitted edit-arg tokens**). | tokens | Lower is better |
| 4 | **Error-diagnosis / repair tokens** | Sum of all tokens (model reasoning/assistant output + compiler/runtime stderr returned + subsequent repair edit payloads) generated *after* the first failing compile/test attempt until the final passing state (or timeout). Equals `0` on a first-attempt pass. | tokens | Lower is better |
| 5 | **Tool calls** | Total count of tool invocations (`read`, `search`, `edit`, `compile`, `run/test`) from task prompt receipt to final submission. Reported broken down by category. | count | Lower is better |
| 6 | **Compile attempts** | Total invocations of `sting` / `sting check` or `rustc` / `cargo check` / `cargo test` until passing (including syntax, type, borrow, and test-build failures). | count | Lower is better |
| 7 | **First-attempt correctness** | Binary indicator (`1` if the agent's very first compiled edit passes the entire hidden + visible oracle test suite with zero subsequent edits; `0` otherwise). Reported as fraction `k / n` with Wilson 95% CI. | % | Higher is better |
| 8 | **Limited-context completion** | Pass rate when the harness enforces a hard sliding-window / total-input budget cap at **`4,096`**, **`8,192`**, and **`16,384`** `o200k_base` tokens (prompt + tool outputs + file contents + compiler diagnostics). Runs exceeding the cap before passing count as `fail (context_overflow)`. | % per cap | Higher is better |
| 9 | **Small-model success rate** | Pass rate across 3 pinned capability tiers: **Tier S** (small 7B–14B open-weights / fast-lite), **Tier M** (mid 32B–70B / flash-class), **Tier L** (frontier reasoning). Reported separately per tier — never pooled. | % per tier | Higher is better |

### Derived Efficiency Ratios
- **Total Agent Tokens (`TAT`)** = `comprehension + dependency_context + modification + repair + tool_overhead`
- **Tokens per Passing Task (`TPPT`)** = `sum(TAT over all runs including failures) / count(passing runs)` (penalizes brittle languages that burn tokens on retries!)
- **Semantic Locality Score (`SLS`)** = `lines_modified / (files_read + dependency_files_needed)` (higher means changes stay localized with minimal fan-out)

---

## 2. Harness & Statistical Controls

1. **Identical environment & warm tool surface:** Same container image, CPU/RAM limits, and tool schema (`read_file`, `edit_file`, `search`, `check`, `run_tests`). `sting check` vs `cargo check` stdout/stderr are both returned verbatim.
2. **No solution leakage:** Agent receives only the task workspace copy containing the baseline source, visible smoke test(s), and build config (`Cargo.toml` for Rust, bare file for Sting). Hidden grading tests live outside the sandbox and run only after submission.
3. **Budget & step caps:** Hard cap of `max_tool_calls = 20`, `max_compile_attempts = 8`, `wall_timeout_s = 120` per run (except limited-context runs which also cap input tokens at 4k / 8k / 16k).
4. **Determinism & sample size:**
   - Pin exact model snapshot IDs, tokenizer version, compiler SHA-256, and `rustc --version`.
   - `temperature = 0.0` (or `0.2` if measuring `pass@k` with `k=5`; report setting explicitly).
   - Minimum `n = 10` paired runs per `(task, language, model_tier)` for Tier L, `n = 20` for Tiers M & S.
   - Randomize language execution order per seed (`seed = 20261222`) to prevent cache/rate-limit drift.
5. **Reporting:** Continuous metrics report **median, IQR, min, max**. Binary metrics report **`k / n`, percentage, and Wilson 95% confidence interval**. Always report **static token baselines alongside dynamic agent results** so readers can separate source density from error-recovery efficiency.

---

## 3. Three Strictly Equivalent Task Pairs (Sting vs Rust)

Each task pair starts from the verified 1:1 baseline pair:
- **KV baseline:** `examples/kv_store_m66.sting` (1,487 `o200k` tok) ↔ `bench/suite/workloads/incremental_edit/kv_store_rs/src/main.rs` (1,387 `o200k` tok)
- **BMP baseline:** `examples/bmp_m66.sting` (1,587 `o200k` tok) ↔ `bench/suite/workloads/incremental_edit/bmp_rs/src/main.rs` (1,465 `o200k` tok)

> Note: Run these same task specs again once Sting lands `impl` methods, structural `==`, `Drop`, and `std::binary` to measure the real *delta* in agent efficiency from language evolution!

---

### Task Pair A — Add Per-Tenant Quota & TTL Expiry to `kv_store`

**Prompt summary (identical semantics for both languages):**
Extend `KvStore` with:
1. Per-tenant key quota: add field `max_per_owner: i32` (initialized to `4` in `new()`/`kv_new()`, or constructor `with_quota(limit)` keeping `new()` defaulting to `4`; if `limit <= 0`, treat invalid quota error code `-6` when calling `set_quota(owner_limit)`).
   - Wait — keep it minimal and exact for strict grading:
     - Store `quota: i32` on `KvStore` (default `4` in `new()`).
     - Add `ttl: i32` (expiration tick; `0` means "never expires") to `Entry`.
     - Add `put_ttl(..., owner, key, value, meta, expires_at)` (existing `put` delegates with `expires_at = 0` for non-expiring entries).
     - Add `expire_at(&mut self, now: i32) -> i32`: removes every occupied entry where `entry.ttl != 0 && entry.ttl <= now`, decrements `count`, and returns the number of evicted entries. If `now < 0`, return `-1` without mutating state.
     - Enforce per-tenant quota on **new key inserts only** (updates to an existing key owned by the same `owner` MUST succeed even when at quota!): if `owner_count(owner) >= quota`, return `-6`.
     - On `put_ttl`, if `expires_at < 0`, return `-1` without mutating state.
     - On `get_at(&self, now, owner, key)`: if an entry exists with `ttl != 0 && ttl <= now`, treat as missing (`status = -3`).

**Exact Hidden Oracle Test Cases (12 assertions):**
1. Initial `quota == 4`; inserting 4 keys for `alice` succeeds (`0`).
2. Updating an existing `alice` key at quota succeeds (`0`, `version` increments).
3. Inserting a 5th distinct key for `alice` fails with `-6`; `count` unchanged.
4. `bob` can still insert 4 keys (`0`), filling store to `count == 8`; 5th `bob` key returns `-6` (quota checked before or at insert; verify store still has `count == 8`).
5. `put_ttl(alice, 50, 500, 1, -1)` returns `-1`.
6. After deleting one `alice` key, `put_ttl(alice, 50, 500, 1, 100)` succeeds (`0`).
7. `get_at(99, alice, 50)` returns `status == 0, value == 500`.
8. `get_at(100, alice, 50)` returns `status == -3` (inclusive boundary `ttl <= now`).
9. `expire_at(-5)` returns `-1` and leaves `count == 8`.
10. `expire_at(99)` returns `0` and leaves `count == 8`.
11. `expire_at(100)` returns `1`, decrements `count` to `7`, and frees `alice`'s quota slot.
12. `alice` can now insert key `51` (`0`) and `owner_count(alice) == 4`.

**Why this task discriminates languages well:**
Tests adding a struct field, threading a parameter across helpers/methods, updating literals/defaults in multiple places, preserving ownership isolation, and keeping helper/test boilerplate small. In M66 Sting, `st.slots[i]` repetition and `kv_*` free-fn signatures increase comprehension/edit touchpoints compared to `impl` + iterators.

---

### Task Pair B — Add 32-bit BGRA Validation to `bmp_decode`

**Prompt summary (identical semantics for both languages):**
Extend `decode_bmp` / `decode` to support **both** existing 24-bit uncompressed BMPs AND 32-bit BGRA BMPs:
1. Accept `dib_size` values `40` (`BITMAPINFOHEADER`), `108` (`BITMAPV4HEADER`), or `124` (`BITMAPV5HEADER`). All other DIB sizes return status `4`.
2. Accept:
   - `bpp == 24` with `compression == 0` (`BI_RGB`): `bytes_per_pixel = 3`, row `stride` rounded up to multiple of 4 bytes.
   - `bpp == 32` with `compression == 0` (`BI_RGB`): `bytes_per_pixel = 4`, `stride = width * 4` (already 4-byte aligned, still overflow-checked!).
   - `bpp == 32` with `compression == 3` (`BI_BITFIELDS`): requires `dib_size >= 40` and `file_len >= 66` and `pixel_offset >= 66` (otherwise status `7` if `pixel_offset < 66`, status `2` if `file_len < 66`). Read the 4 channel masks (bytes `54..70`, or `54..66` if only RGB — for this strict spec read **4 `u32_le` masks at offsets 54, 58, 62, 66**, requiring `file_len >= 70` and `pixel_offset >= 70` for `BI_BITFIELDS` BGRA32):
     - Red mask   == `0x00FF_0000`
     - Green mask == `0x0000_FF00`
     - Blue mask  == `0x0000_00FF`
     - Alpha mask == `0xFF00_0000`
     - Any other mask combination returns status `4`.
3. Add field `bpp: i32` to `BmpInfo` (set to `0` in `fail(status)`, `24` or `32` on success).
4. All existing error codes (`1` bad magic, `2` truncated, `3` bad declared, `4` unsupported format/mask/dims, `5` overflow/dims > 100M, `6` read failure, `7` bad pixel_offset, `8` declared < offset + pixel_bytes) must remain intact.

**Exact Hidden Oracle Test Cases (10 assertions):**
1. Existing 24-bit 3×2 BMP still decodes with `status == 0, bpp == 24, stride == 12, pixel_bytes == 24`.
2. 32-bit `BI_RGB` 3×2 BMP (`dib=40, len=78, offset=54`) decodes with `status == 0, bpp == 32, stride == 12, pixel_bytes == 24`.
3. 32-bit `BI_RGB` 1×1 BMP (`dib=40, len=58, offset=54`) decodes with `status == 0, bpp == 32, stride == 4, pixel_bytes == 4`.
4. 32-bit `BI_BITFIELDS` (`dib=108, compression=3, offset=122, len=146`) with valid BGRA masks decodes with `status == 0, bpp == 32, stride == 12, pixel_bytes == 24`.
5. 32-bit `BI_BITFIELDS` with swapped R/B masks (`0x0000_00FF, 0x0000_FF00, 0x00FF_0000, 0xFF00_0000`) returns `status == 4`.
6. 32-bit `BI_BITFIELDS` with `pixel_offset == 54` (< 70) returns `status == 7`.
7. 32-bit `BI_BITFIELDS` with `file_len == 68` (< 70) returns `status == 2`.
8. 24-bit with `compression == 3` returns `status == 4`.
9. `dib_size == 52` returns `status == 4`.
10. Huge width `300_000_000` (with valid file_len=54) returns `status == 5` (no panic/wrap).

**Why this task discriminates languages well:**
Exposes binary-parsing ergonomics: hand-counted byte offsets + manual `read_u32_le`/`put_u32_le` helpers (M66 Sting) vs `Cursor` methods vs declarative `layout(le)` structs, plus `defer { buf_free(...); }` burden when constructing extra test buffers.

---

### Task Pair C — Diagnose & Fix 2 Injected Safety/Logic Bugs

Start from copies of the baseline files with **exactly two** deterministic single-line mutations injected in each language:

| Bug ID | File | Injected Mutation (identical semantics in Sting & Rust) | Symptom / Failure Mode | Expected Fix |
|---|---|---|---|---|
| **Bug C1** (logic / isolation) | `kv_store` (`delete`) | Change cross-owner guard `if slot.owner != owner { return -3; }` → `if slot.owner == owner { return -3; }` (or remove decrement `count -= 1` — use **inverted guard** OR **missing `count -= 1`**; canonical pair: **remove `count -= 1` (Sting line 62 / Rust line 93)**). | `assert(st.count == 7)` fails after deleting `alice`'s key `11`; subsequent insert leaves `count == 8` only by accident or fails capacity checks on reuse. | Restore `st.count -= 1;` / `self.count -= 1;` before returning `0`. |
| **Bug C2** (safety / bounds) | `bmp_decode` (`decode`) | Change `if pixel_bytes > file_len - pixel_offset { return Err(2); }` → `if pixel_bytes > file_len { return Err(2); }` (Sting line 69 / Rust line 119). | Truncated-payload attack test with `file_len = 78, pixel_offset = 60, pixel_bytes = 24` erroneously returns `status == 0` instead of `status == 2`, allowing out-of-bounds pixel reads past EOF! | Restore `file_len - pixel_offset` check (safely after `pixel_offset <= file_len` check on line 61/102). |

**Verification Oracle:**
- Both baseline tests pass AND a hidden regression test for Bug C1 (delete + re-insert capacity check checking `count` after every op) AND Bug C2 (`pixel_offset = 60, file_len = 78, width = 3, height = 2, pixel_bytes = 24` → MUST return `status == 2`, NOT `0` or `8`).
- **Why this task discriminates languages well:** Measures **error-diagnosis/repair tokens**, **compile attempts**, and **small-model bug localization** without changing API surfaces.

---

## 4. Reproducing Static Token Attribution

On `sting-node` (requires `tiktoken 0.14.0` in `/tmp/tiktoken-venv`):

```bash
/tmp/tiktoken-venv/bin/python bench/suite/ai_efficiency/attribute_tokens.py \
    --root ~/sting \
    --json bench/suite/ai_efficiency/attribution-2026-12-22.json
```

The script enforces exact conservation assertions (`sum(categories) == total_tokens` and `sum(sections) == total_tokens`) for both `o200k_base` and `cl100k_base`, reports cross-boundary BPE merge counts explicitly, and runs full-file surgical ablation diffs so BPE boundary effects are never obscured.
