# Sting Standard Library (`stdlib/`)

Zero-dependency, pure-Sting reusable library modules compiled with the seed compiler.
Each module has a standalone test program verified on `sting-node` (Linux x86_64).

| Module | Purpose | Test Suite | Result |
| --- | --- | --- | --- |
| [`base64.sting`](base64.sting) | RFC 4648 Base64 and Base64URL encode/decode | [`base64_test.sting`](base64_test.sting) | `61` passed (`rc=0`) |
| [`http_util.sting`](http_util.sting) | URL/percent coding, query strings, header utilities | [`http_util_test.sting`](http_util_test.sting) | `106` passed (`rc=0`) |
| [`json.sting`](json.sting) | Strict RFC 8259 JSON validator & structural stats parser (UTF-8, surrogate pairs, strict numbers, bounded `max_depth`) | [`json_test.sting`](json_test.sting) | `88` passed (`rc=0`) |
| [`crc32.sting`](crc32.sting) | IEEE 802.3 reflected CRC-32 (`0xEDB88320`, one-shot & chunked `str`/`Buf`/range) | [`crc32_test.sting`](crc32_test.sting) | `22` passed (`rc=0`) |
| [`hex.sting`](hex.sting) | Strict lowercase, strict uppercase, and case-insensitive hex codec (`str`/`Buf`, atomic decode; complements lowercase-only helpers in `base64.sting`) | [`hex_test.sting`](hex_test.sting) | `53` passed (`rc=0`) |
| [`semver.sting`](semver.sting) | Strict core SemVer (`MAJOR.MINOR.PATCH`) `copy struct`, `==`, `cmp_ver`, caret `is_compatible`, formatter | [`semver_test.sting`](semver_test.sting) | `46` passed (`rc=0`) |
| [`csv.sting`](csv.sting) | Checked `i64` field parser, checked addition, atomic comma-separated row parser (`?`), `CsvStats` | [`csv_test.sting`](csv_test.sting) | `63` passed (`rc=0`) |
| [`sha256.sting`](sha256.sting) | FIPS 180-4 SHA-256 (native `u32`, `u32_wrapping_add`/`u32_rotr`, streaming & one-shot `str`/`Buf`) | [`sha256_test.sting`](sha256_test.sting) | `21` passed (`rc=0`) |
| [`url.sting`](url.sting) | Strict offline RFC 3986 percent-encode/decode & URL parser (`scheme`/`host`/`port`/`path`/`query`/`fragment`; complements `http_util.sting`) | [`url_test.sting`](url_test.sting) | `51` passed (`rc=0`) |
| [`stats.sting`](stats.sting) | Checked `i64` (`gcd`, `lcm`, `checked_sum`, `min`, `max`) & `f64` (`mean`, `variance`, `sample_variance`, `stddev`, `dot`, `clamp`) | [`stats_test.sting`](stats_test.sting) | `65` passed (`rc=0`) |
| [`path.sting`](path.sting) | Safe POSIX path utils (`normalize`, sandboxed `join`, `dirname`, `basename`, `extension`, `is_abs`; rejects CTL/NUL/`\\`/escaping `..`) | [`path_test.sting`](path_test.sting) | `59` passed (`rc=0`) |
| [`toml_lite.sting`](toml_lite.sting) | Strict TOML-subset parser (`[section]`, basic strings w/ escapes, strict `i64`, `bool`, `#` comments; atomic errors `1..=10`) | [`toml_lite_test.sting`](toml_lite_test.sting) | `50` passed (`rc=0`) |
| [`sort.sting`](sort.sting) | Worst-case O(n log n) iterative heapsort, `is_sorted`, `binary_search`, `dedup` for `i32`/`i64` | [`sort_test.sting`](sort_test.sting) | `11` passed (`rc=0`) |
| [`ws.sting`](ws.sting) | RFC 6455 WebSocket library (pure SHA-1 + Base64, handshake validator, strict 7/16/64-bit wire frame codec, masking, close codes, fragmentation reassembler, pure `needs()`) | [`ws_test.sting`](ws_test.sting) | PASS (seed + Stage 2 ASan/LSan `0 B`) |
| [`sql_lite.sting`](sql_lite.sting) | Parameterized relational in-memory table & transaction engine (`Int`/`Text`/`Bool`, O(1) open-addressing PK index `PK_CAP=256`, bound `ParamVal`, `BEGIN`/`COMMIT`/`ROLLBACK` undo log w/ pool rewind, scans, sort, pure `needs()`) | [`sql_lite_test.sting`](sql_lite_test.sting) | PASS (seed + Stage 2 ASan/LSan `0 B`) |

All 10 newer modules (`crc32`, `hex`, `semver`, `csv`, `sha256`, `url`, `stats`, `path`, `toml_lite`, `sort`) target the pure M80/M81 baseline (no M83 builtins required).

Run any test suite:

```sh
sting -o /tmp/base64_test stdlib/base64_test.sting && /tmp/base64_test
sting -o /tmp/http_util_test stdlib/http_util_test.sting && /tmp/http_util_test
sting -o /tmp/json_test stdlib/json_test.sting && /tmp/json_test
sting -o /tmp/crc32_test stdlib/crc32_test.sting && /tmp/crc32_test
sting -o /tmp/hex_test stdlib/hex_test.sting && /tmp/hex_test
sting -o /tmp/semver_test stdlib/semver_test.sting && /tmp/semver_test
sting -o /tmp/csv_test stdlib/csv_test.sting && /tmp/csv_test
sting -o /tmp/sha256_test stdlib/sha256_test.sting && /tmp/sha256_test
sting -o /tmp/url_test stdlib/url_test.sting && /tmp/url_test
sting -o /tmp/stats_test stdlib/stats_test.sting && /tmp/stats_test
sting -o /tmp/path_test stdlib/path_test.sting && /tmp/path_test
sting -o /tmp/toml_lite_test stdlib/toml_lite_test.sting && /tmp/toml_lite_test
sting -o /tmp/sort_test stdlib/sort_test.sting && /tmp/sort_test
```

Status: all 13 suites verified (`696/696` assertions passing on `sting-node`: `255` original + `184` Wave 1 + `137` Wave 2 + `120` Wave 3). Note: modules are currently included by copy/import convention; a unified module package registry is future work.
