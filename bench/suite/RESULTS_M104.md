# M104 measurements on sting-node, 2026-12-29

From the repository root after the builds finished, run `python3 bench/suite/interleaved_m104.py --sting compiler/target/release/sting --out bench/suite/raw-m104-2026-12-29.json`. [Raw samples and commands](raw-m104-2026-12-29.json) include input hashes, all round orders, exit checks, binary sizes and compiler versions.

The host used Intel(R) Core(TM) i7-9700 CPU @ 3.00GHz, GCC 13.3.0 and rustc 1.100.1. The benchmark uses the existing checked compute implementations with release optimization. Rust enables overflow checks. Three warmups precede 31 measured rounds with randomized order and seed 104. Each wall time includes starting and waiting for a process. Times below are median / p95 in milliseconds.

| Workload | C | Rust | Sting |
| --- | ---: | ---: | ---: |
| Hello | 0.339 / 0.402 | 0.444 / 0.516 | 0.343 / 0.427 |
| Compute 3,000 | 1.210 / 1.255 | 1.385 / 1.438 | 1.080 / 1.110 |
| Compute 25,000 | 36.678 / 37.740 | 35.135 / 36.354 | 29.477 / 30.304 |

All three executables agreed on exit code 42 for hello and checksums 14, 190, 4 and 194 for inputs 500, 3,000, 10,000 and 25,000. These measurements apply to this machine and these programs.

## One-function rebuild

Each round changes the multiplier in `compute_checksum` to a new value. Both compiler modes rebuild and link, and the harness checks that each pair of outputs agrees. The cache reused seven of eight scalar objects after the first build. Median rebuild time was **65.973 ms with caching** and **56.326 ms without**. The cache took 17.1% longer here and remains opt-in. The measurements exclude execution of the edited binary.

The measured compiler SHA-256 is `a01b0a0a83a9907e1f5f726ec6a3d12057f45b4c6dbf80f7d244200f6055c05b`. It matches the promoted binary at `/home/trace/sting/compiler/target/release/sting`.
