# Sting AgentBench 0.1

Measure how much work the same local model spends getting a correct answer in Rust and Sting. This is a constrained coding agent with a compile-and-repair loop. It does not capture separate Antigravity sessions.

## First run on Linux

Use Python 3.10+ with an existing local OpenAI-compatible chat completions server at 127.0.0.1 port 8080. Supply its actual model ID. No API key, pip install or compiler is needed for the two reading tracks.

```sh
python3 -m unittest -v
python3 bench.py --model "$MODEL" --track decoder --out decoder.jsonl
python3 bench.py --model "$MODEL" --track read --out read.jsonl
```

For the full run, copy a trusted Linux Sting executable built for the container's architecture and glibc into this directory under the name sting. Use a disposable Linux worker with Docker. The build pulls the Rust base image. Ensure your Sting build can find its C compiler and any required runtime libraries in that image.

```sh
cp /path/to/compiler/target/release/sting ./sting
docker build -t sting-agentbench:local .
python3 bench.py --model "$MODEL" --reps 2 --attempts 3 --limit 1024 --out paired.jsonl
python3 bench.py --report paired.jsonl
```

Use --port for a different local port. The runner checks reference programs in both languages before starting coding trials. A toolchain failure here stops the run. Each submitted program compiles and runs in a temporary unprivileged container with no network or host mounts and bounded resources. Treat generated code as untrusted. Containers share a kernel. Keep secrets off the worker. Logs contain model responses and diagnostics.

## Interpret the results

- **read** uses eight identical syntax snippets with different language labels. This controls for model familiarity. It cannot establish a syntax density advantage.
- **decoder** tests the two original M65 BMP decoders on twelve independent changes, scored together. The answer keys follow each implementation by source inspection. Their length handling differs. Keep this historical test separate from comparisons of equivalent functionality.
- **write** requires four new functions. **repair** gives four defective functions. Each gets four public cases and a separate final set of boundary and seeded inputs. Hidden failures end the trial without feedback. These are small integer tasks. Extend with multi-file projects before making broad claims about language productivity.
- Hold the model, tokenizer, settings and output allowance fixed. Each trial starts fresh. Two repetitions reverse which language goes first. Repeated prompts at temperature zero are correlated. Record the actual model build, server settings, cache behavior, hardware and compiler revisions with results.
- Compare first-attempt and final successes first. Tokens per success divides all input and completion tokens, including unsuccessful trials and repeated context, by verified successes. Joint savings compare total tokens on tasks both solved. Positive means Sting spent fewer tokens. Missing usage or a zero denominator yields None. Cached and reasoning breakdowns stay in raw usage without being added twice. Server-reported usage is authoritative for this harness.
- Wall time includes container startup, compiler and model latency. It does not measure native program performance. JSONL records include prompts, attempts, usage, latency, verdicts, settings, suite digest and Docker image ID for coding runs. Report one log at a time. Incomplete pairs are excluded. Review generated answers for hardcoding before publication.

## Optional compiler work

These are separate patches for the LF-normalized M65 seed compiler and sample program. Check for equivalent changes first on later branches. Use a clean disposable checkout. Set KIT to this package's absolute directory and run from the checkout root. Stop if either check fails. Never force a patch over newer code.

```sh
set -e
git apply --check "$KIT/native/buf.patch" "$KIT/native/bmp.patch"
git apply "$KIT/native/buf.patch" "$KIT/native/bmp.patch"
python3 "$KIT/native/verify.py" "$PWD"
export CARGO_BUILD_JOBS=1
cargo test --manifest-path compiler/Cargo.toml
cargo build --release --manifest-path compiler/Cargo.toml
compiler/target/release/sting "$KIT/native/smoke.sting" -o ./buf_check
./buf_check
compiler/target/release/sting examples/bmp_m63.sting -o ./bmp_check
./bmp_check
```

buf.patch registers buf_u16_le and buf_u32_le with (Buf, i32) -> i64, allowing the full unsigned result and negative errors. buf_put_u16_le and buf_put_u32_le accept (Buf, i32, u32) -> i32 and overwrite existing bytes. Success is 0. Invalid handles or oversized 16-bit values return -1, out-of-range accesses return -3, and negative handles propagate. Bounds are checked before mutation. Ownership is unchanged. This covers the seed checker and C runtime only. Method syntax, self-host parity and automatic destruction are outside the patch.

bmp.patch aligns M65 sample declared-length validation with its Rust counterpart and adds regression checks. The frozen decoder prompts remain unchanged.

Local verification covered the Python tests, patch application to normalized M65 files and GCC/UBSan differential checks of the extracted runtime. Compiler integration, Docker execution and real model measurements require the target machine.
