# Sting AgentBench v2 — Permanent Rust-vs-Sting AI Engineering Benchmark

Preserves the original `Sting-AgentBench` 0.1 (`bench.py`, `tasks.py`, `test_bench.py`, `fixtures/`, `Dockerfile`, `native/`) intact (`7/7` unit tests pass, `native/verify.py` `10,000` UBSan differential cases pass against live M70 `compiler/src/codegen.rs`) and expands it into a **9-category permanent real-world suite** ([`suite_v2.py`](suite_v2.py), [`runner_v2.py`](runner_v2.py)).

## Categories (9 × paired Rust & Sting = 18 tasks per model)

| Task ID | Category | Mode | What it tests |
|---|---|---|---|
| `backend_kv_quota` | Backend | write | 8-slot multi-tenant KV store with per-owner quota + versioning |
| `http_header_check` | HTTP automation | write | Strict `Content-Length` parser rejecting CRLF/NUL/space/sign/overflow |
| `binary_bmp32` | Binary parsing | write | 24-bit BGR + 32-bit BGRA BMP header parser with overflow-safe stride |
| `math_rat_gcd` | Math | write | Exact reduced `i64` rational arithmetic & cross-reduced addition |
| `concurrency_sum` | Concurrency | write | Parallel chunked prime sum (`spawn`/`join` vs `std::thread::spawn`) |
| `multifile_ledger` | Multi-file | multifile | 2-file `mod ledger;` account transfer conserving total balance |
| `debug_framing` | Debugging | repair | Diagnose & fix 2 subtle bugs in binary frame parser |
| `refactor_impl` | Refactoring | refactor | Migrate free-function `Vec2` API to inherent `impl Vec2` |
| `comprehend_code` | Comprehension | comprehend | Predict exact 6 outputs of unfamiliar code without executing it |

## Running

```bash
# List tasks & verify independent comprehension oracle
python3 bench/agentbench/runner_v2.py --list
python3 bench/agentbench/runner_v2.py --check-truth

# Grade a single submission (isolated tempdir, compile + execute + hidden verifier)
python3 bench/agentbench/runner_v2.py --grade --lang Sting --task binary_bmp32 --code-file path/to/sol.sting
python3 bench/agentbench/runner_v2.py --grade --lang Rust  --task binary_bmp32 --code-file path/to/sol.rs

# Report across models/languages from JSONL results
python3 bench/agentbench/runner_v2.py --report bench/agentbench/results/2026-12-22-multimodel.jsonl
```

## Anti-contamination rules
- Contestants must NOT inspect `examples/`, `compiler/`, `selfhost/`, or `VERIFIERS` in `suite_v2.py`.
- Maximum 3 attempts per task; every compile error, runtime error, retry, and failure is recorded honestly.
- Complete session telemetry is pulled directly from each agent's transcript (`input_tokens`, `cache_read_tokens`, `output_tokens`, `tool_calls`, `compile_errors`, `retries`, `first_attempt_pass`, `passed`).
- Docker sandbox (`Dockerfile` + `bench.py`) remains available for untrusted local OpenAI-compatible HTTP endpoints; `sting-node` currently lacks Docker and a local LLM server, so live multi-model sessions use isolated blind subagents (`flash_lite`, `flash`, `pro`) graded on `sting-node`.
