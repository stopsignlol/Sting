# Sting 1.0.0 measurements

Recorded 2026-12-30T05:51:19.063165+00:00 on sting-node, Intel(R) Core(TM) i7-9700 CPU @ 3.00GHz. The native compiler was the promoted 3,478,264-byte binary with SHA-256 `bff74cff7a4025885037c522eefcb419de2c2d55475506e6234611a8d7fec3ab`.

Run from the repository root with GCC, Rust and Python on the path.

```sh
python3 bench/suite/interleaved_m104.py --sting /home/trace/sting/compiler/target/release/sting --out bench/suite/raw-v1-2026-12-30.json
```

The [raw record](raw-v1-2026-12-30.json) contains every sample, round order, checksum, binary size, command and source digest. The runner uses three warmup rounds and 31 timed rounds per configuration, interleaving languages in randomized order with seed 104. GCC 13.3.0 and rustc 1.100.1 used optimization level 3. Rust overflow checks were enabled. Sting used the default C backend with `--release`.

## Process time

Median / p95 milliseconds, including launch, file input where applicable, and exit.

| Program | Sting | Checked C | Checked Rust |
| --- | ---: | ---: | ---: |
| Hello | 0.328 / 0.404 | 0.347 / 0.401 | 0.462 / 0.529 |
| Compute 3,000 | 1.059 / 1.088 | 1.194 / 1.266 | 1.365 / 1.413 |
| Compute 25,000 | 29.398 / 30.185 | 36.550 / 36.770 | 35.034 / 35.154 |

Hello returned 42 in all three languages. The checked prime, Collatz and GCD workload returned 14, 190, 4 and 194 for inputs 500, 3,000, 10,000 and 25,000. These comparisons establish agreement on exit checksums only. The small hello test is dominated by process launch. The compute results describe these programs on one host.

## One-function rebuild

The harness changed the checksum multiplier each round. All 34 pairs of edited executables agreed. The cache reused seven of eight eligible objects after its initial build. Median edit-to-executable time was 56.504 ms for whole compilation and 65.552 ms with the object cache. Caching added 16.0% on this workload. It remains opt-in.
