"""Permanent Rust-vs-Sting AI Engineering Benchmark Suite v2.0.

Covers 9 real-world categories with strictly equivalent specifications,
independent verification harnesses, and public/hidden checks:
  1. backend_kv_quota   — multi-tenant KV store with per-owner quota
  2. http_header_check  — HTTP/1.1 header/CRLF/Content-Length validator
  3. binary_bmp32       — 24-bit BGR / 32-bit BGRA BMP header parser
  4. math_rat_gcd       — checked exact rational add/reduce in i64
  5. concurrency_sum    — parallel chunked work sum (spawn/join vs std::thread)
  6. multifile_ledger   — 2-module account transfer + invariant audit
  7. debug_framing      — fix 2 subtle injected bugs in binary frame parser
  8. refactor_impl      — refactor free functions to inherent `impl` methods
  9. comprehend_code    — predict exact edge-case behavior of unfamiliar code

Every task uses identical semantic requirements and exit-code test harnesses
across Rust and Sting. Zero task-specific compiler hacks or abbreviations.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from typing import Dict, List


@dataclass(frozen=True)
class TaskV2:
    task_id: str
    category: str
    mode: str  # "write" | "repair" | "refactor" | "comprehend" | "multifile"
    prompt_common: str
    language_notes: Dict[str, str]
    # Harness files appended/mounted around the submitted code (never shown to agent for hidden checks).
    expected_stdout: Dict[str, str] = field(default_factory=dict)  # lang -> expected stdout (exit 0)
    starter_files: Dict[str, Dict[str, str]] = field(default_factory=dict)  # lang -> {filename: content}
    comprehend_answer: Dict[str, List[int]] = field(default_factory=dict)  # lang -> exact int list


TASKS_V2: List[TaskV2] = [
    TaskV2(
        task_id="backend_kv_quota",
        category="backend",
        mode="write",
        prompt_common=(
            "This is a bounded 8-slot multi-tenant key-value store with per-owner quota:\n"
            "- Check table full (`-2`) BEFORE per-owner quota (`-6`) when inserting a new key.\n"
            "- `owner <= 0` -> return `-1` (put/delete/owner_count) or `status = -1` (get).\n"
            "- Each owner may hold at most `max_per_owner` distinct live keys (`put` of an existing key owned by the same owner updates value & increments version without consuming quota; new key when owner already has `max_per_owner` returns `-6`).\n"
            "- Existing key owned by another owner: `put` returns `-4`, `delete` returns `-3`, `get` returns `status = -3`.\n"
            "- Missing key: `get` returns `status = -3`, `delete` returns `-3`.\n"
            "- Full 8-slot table (when quota allows): `put` returns `-2`.\n"
            "- Valid `put` returns `0`; valid `delete` frees the slot, decrements `count`, returns `0`.\n"
            "- Provide `KvStore::new(max_per_owner: i32) -> Self` and methods `put(&mut self, owner: i32, key: i32, value: i32) -> i32`, `get(&self, owner: i32, key: i32) -> KvResult`, `delete(&mut self, owner: i32, key: i32) -> i32`, `owner_count(&self, owner: i32) -> i32` where `KvResult` has fields `status, value, version: i32`.\n"
            "Write `main` running tests or omit `main`? Omit `main`; a verifier `main` will be appended."
        ),
        language_notes={
            "Sting": "Use Sting syntax: `struct`, inherent `impl`, `for i in 0..8`, `==` works on `KvResult` structs. Do not use `#[derive]`, `Option::as_ref`, `usize`, or `pub` if unnecessary.",
            "Rust": "Use idiomatic Rust (`#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]` allowed, no external crates).",
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="http_header_check",
        category="http_automation",
        mode="write",
        prompt_common=(
            "Implement `fn validate_content_length(header_val: &str, max_body: i64) -> i64` (Sting signature: `fn validate_content_length(header_val: str, max_body: i64) -> i64`):\n"
            "Validate a raw HTTP `Content-Length` header value strictly:\n"
            "- Reject empty string -> `-1`.\n"
            "- Reject ANY CR (`13`), LF (`10`), NUL (`0`), space, sign (`+`/`-`), or non-ASCII-digit byte -> `-1`.\n"
            "- Reject overflow past `i64::MAX` (`9223372036854775807`) -> `-2`.\n"
            "- Reject parsed value `> max_body` (or `max_body < 0`) -> `-3`.\n"
            "- Otherwise return the non-negative parsed byte count (`0..=max_body`).\n"
            "Omit `main`; a verifier `main` will be appended."
        ),
        language_notes={
            "Sting": "Use `str_len(s) -> i32` and `str_byte(s, i) -> i32` (returns byte 0..=255 or negative on error). Use `i64` for arithmetic and compare against `9223372036854775807`. Note: comparisons return `i32` (`0`/`1`).",
            "Rust": "Use standard Rust `header_val.bytes()` / `checked_mul` / `checked_add`. No external crates.",
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="binary_bmp32",
        category="binary_parsing",
        mode="write",
        prompt_common=(
            "Implement a strict BMP header parser accepting BOTH **24-bit BGR** and **32-bit BGRA** uncompressed (compression == 0, planes == 1, DIB size == 40) BMP images:\n"
            "Return `BmpInfo { status, width, height, bpp, stride, pixel_bytes, pixel_offset: i32 }` where:\n"
            "- `file_len < 54` -> `status = 2`.\n"
            "- First two bytes != `'B'` (`0x42`), `'M'` (`0x4D`) -> `status = 1`.\n"
            "- Declared file size (u32 LE at offset 2) > `i32::MAX` or `< 54` -> `status = 3`.\n"
            "- Pixel offset (u32 LE at offset 10) > `i32::MAX` or `< 54` or `> file_len` -> `status = 7`.\n"
            "- DIB size (offset 14) != 40, or width <= 0, or height <= 0, or planes (offset 26) != 1, or bpp (offset 28) not in {24, 32}, or compression (offset 30) != 0 -> `status = 4`.\n"
            "- Row stride: for 24-bit, `ceil((width * 3) / 4) * 4`; for 32-bit, `width * 4` (use checked `i64` math so `stride * height > i32::MAX` returns `status = 5`).\n"
            "- `width > 100_000_000 || height > 100_000_000` -> `status = 5`.\n"
            "- `pixel_bytes > file_len - pixel_offset` or `declared > file_len` -> `status = 2`.\n"
            "- `declared < pixel_bytes || pixel_offset > declared - pixel_bytes` -> `status = 8`.\n"
            "- Valid -> `status = 0` with exact fields.\n"
            "Rust signature: `pub fn parse_bmp(buf: &[u8]) -> BmpInfo`. Sting signature: `fn parse_bmp(b: Buf) -> BmpInfo`. Omit `main`."
        ),
        language_notes={
            "Sting": "Sting M70 `Buf` has methods `b.len() -> i32`, `b.get(i) -> i32`, `b.u16_le(i) -> i64`, `b.u32_le(i) -> i64` (negative on error). Structural `==` works on `BmpInfo`.",
            "Rust": "Idiomatic Rust with `u16::from_le_bytes` / `u32::from_le_bytes` and checked math. No external crates.",
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="math_rat_gcd",
        category="math",
        mode="write",
        prompt_common=(
            "Implement exact reduced rational arithmetic in `i64`:\n"
            "- `struct Rat { num: i64, den: i64 }` (invariant: `den > 0`, `gcd(|num|, den) == 1`).\n"
            "- `fn rat_new(num: i64, den: i64) -> Option<Rat>` (returns `None` if `den == 0`).\n"
            "- `fn rat_add(a: Rat, b: Rat) -> Option<Rat>` (cross-reduced to minimize overflow: `g = gcd(a.den, b.den)`, compute exact sum, return reduced `Rat`).\n"
            "- `fn rat_eq(a: Rat, b: Rat) -> bool` (in Rust) / `fn rat_eq(a: Rat, b: Rat) -> i32` (in Sting: 1 if equal, 0 else).\n"
            "Handle negative numerators and negative denominators cleanly (`rat_new(2, -4) == Rat { num: -1, den: 2 }`). Omit `main`."
        ),
        language_notes={
            "Sting": "Use `i64` for all arithmetic, `copy struct Rat { num: i64, den: i64 }` (value semantics, 2 tokens vs Rust's `#[derive(Copy, Clone)]`), `Option<Rat>` with `Some`/`None`, and `match` arms with `return` or `{ ... }` blocks. Remember `%` is checked remainder and `i64` literals are unsuffixed.",
            "Rust": "Use standard Rust `i64` with `Option<Rat>`. No external crates.",
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="debug_framing",
        category="debugging",
        mode="repair",
        prompt_common=(
            "The frame parser below parses a 6-byte header `[magic_lo: u8, magic_hi: u8, ver: u8, flags: u8, len_lo: u8, len_hi: u8]` followed by `len` payload bytes (magic must be `0x53, 0x54`, ver must be `1`, total frame must contain all `6 + len` bytes, and return `len` as `i32` or a negative error: `-1` short header, `-2` bad magic, `-3` bad version, `-4` truncated payload).\n"
            "It contains **2 subtle bugs**. Fix both bugs while keeping the signature and error codes intact. Omit `main`."
        ),
        language_notes={
            "Sting": "Preserve `fn parse_frame(b: Buf) -> i32`. M70 supports `b.len()`, `b.get(i)`, `b.u16_le(i)`.",
            "Rust": "Preserve `pub fn parse_frame(buf: &[u8]) -> i32`.",
        },
        starter_files={
            "Sting": {
                "frame.sting": (
                    "fn parse_frame(b: Buf) -> i32 {\n"
                    "    if b.len() <= 6 { return -1; }\n"
                    "    if b.get(0) != 0x53 || b.get(1) != 0x54 { return -2; }\n"
                    "    if b.get(2) != 1 { return -3; }\n"
                    "    let len = (b.get(4) << 8) | b.get(5);\n"
                    "    if b.len() < 6 + len { return -4; }\n"
                    "    len\n"
                    "}\n"
                )
            },
            "Rust": {
                "frame.rs": (
                    "pub fn parse_frame(buf: &[u8]) -> i32 {\n"
                    "    if buf.len() <= 6 { return -1; }\n"
                    "    if buf[0] != 0x53 || buf[1] != 0x54 { return -2; }\n"
                    "    if buf[2] != 1 { return -3; }\n"
                    "    let len = ((buf[4] as i32) << 8) | (buf[5] as i32);\n"
                    "    if (buf.len() as i32) < 6 + len { return -4; }\n"
                    "    len\n"
                    "}\n"
                )
            },
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="refactor_impl",
        category="refactoring",
        mode="refactor",
        prompt_common=(
            "Refactor the free-function `Vec2` API below into an inherent `impl Vec2` block with:\n"
            "- `Vec2::new(x: i32, y: i32) -> Self`\n"
            "- `fn scale(&mut self, factor: i32)`\n"
            "- `fn dot(&self, other: &Vec2) -> i32`\n"
            "- `fn manhattan(&self) -> i32`\n"
            "Preserve exact arithmetic behavior (including negative coordinates in `manhattan`). Omit `main`."
        ),
        language_notes={
            "Sting": "Sting M68 supports inherent `impl Vec2 { fn ... }` with `Self`, `&self`, `&mut self`, and compound assignment `*=`/`+=`. Return type omitted means `()`.",
            "Rust": "Idiomatic Rust `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Vec2` with `impl Vec2`.",
        },
        starter_files={
            "Sting": {
                "vec2.sting": (
                    "struct Vec2 { x: i32, y: i32 }\n"
                    "fn vec2_new(x: i32, y: i32) -> Vec2 { Vec2 { x, y } }\n"
                    "fn vec2_scale(v: &mut Vec2, factor: i32) { v.x *= factor; v.y *= factor; }\n"
                    "fn vec2_dot(a: &Vec2, b: &Vec2) -> i32 { a.x * b.x + a.y * b.y }\n"
                    "fn vec2_manhattan(v: &Vec2) -> i32 {\n"
                    "    let ax = if v.x < 0 { -v.x } else { v.x };\n"
                    "    let ay = if v.y < 0 { -v.y } else { v.y };\n"
                    "    ax + ay\n"
                    "}\n"
                )
            },
            "Rust": {
                "vec2.rs": (
                    "#[derive(Clone, Copy, Debug, PartialEq, Eq)]\n"
                    "pub struct Vec2 { pub x: i32, pub y: i32 }\n"
                    "pub fn vec2_new(x: i32, y: i32) -> Vec2 { Vec2 { x, y } }\n"
                    "pub fn vec2_scale(v: &mut Vec2, factor: i32) { v.x *= factor; v.y *= factor; }\n"
                    "pub fn vec2_dot(a: &Vec2, b: &Vec2) -> i32 { a.x * b.x + a.y * b.y }\n"
                    "pub fn vec2_manhattan(v: &Vec2) -> i32 { v.x.abs() + v.y.abs() }\n"
                )
            },
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="comprehend_code",
        category="comprehension",
        mode="comprehend",
        prompt_common=(
            "Read the unfamiliar code below carefully (DO NOT execute it). Return ONLY a JSON array of the 6 integer return values for these calls in order:\n"
            "1. `score(0, 5)`\n"
            "2. `score(3, 3)`\n"
            "3. `score(10, 4)`\n"
            "4. `score(5, 0)`\n"
            "5. `score(7, 2)`\n"
            "6. `score(1, 9)`"
        ),
        language_notes={
            "Sting": "Sting uses checked i32 arithmetic; `if` / `match` tails return implicitly; `%` is remainder.",
            "Rust": "Standard Rust semantics.",
        },
        starter_files={
            "Sting": {
                "mystery.sting": (
                    "enum Mode { Low, Mid, High }\n"
                    "fn classify(a: i32, b: i32) -> Mode {\n"
                    "    if a == 0 || b == 0 { return Mode::Low; }\n"
                    "    if a == b { Mode::Mid } else { Mode::High }\n"
                    "}\n"
                    "fn score(a: i32, b: i32) -> i32 {\n"
                    "    let m = classify(a, b);\n"
                    "    let base = match m {\n"
                    "        Mode::Low => a + b + 1,\n"
                    "        Mode::Mid => a * a,\n"
                    "        Mode::High => if a > b { (a - b) * 3 } else { (b - a) * 2 },\n"
                    "    };\n"
                    "    let mut acc = base;\n"
                    "    for i in 0..3 {\n"
                    "        if (acc + i) % 2 == 0 { acc += i; } else { acc += 1; }\n"
                    "    }\n"
                    "    acc\n"
                    "}\n"
                )
            },
            "Rust": {
                "mystery.rs": (
                    "enum Mode { Low, Mid, High }\n"
                    "fn classify(a: i32, b: i32) -> Mode {\n"
                    "    if a == 0 || b == 0 { return Mode::Low; }\n"
                    "    if a == b { Mode::Mid } else { Mode::High }\n"
                    "}\n"
                    "pub fn score(a: i32, b: i32) -> i32 {\n"
                    "    let m = classify(a, b);\n"
                    "    let base = match m {\n"
                    "        Mode::Low => a + b + 1,\n"
                    "        Mode::Mid => a * a,\n"
                    "        Mode::High => if a > b { (a - b) * 3 } else { (b - a) * 2 },\n"
                    "    };\n"
                    "    let mut acc = base;\n"
                    "    for i in 0..3 {\n"
                    "        if (acc + i) % 2 == 0 { acc += i; } else { acc += 1; }\n"
                    "    }\n"
                    "    acc\n"
                    "}\n"
                )
            },
        },
        comprehend_answer={
            "Sting": [8, 12, 20, 8, 18, 18],
            "Rust": [8, 12, 20, 8, 18, 18],
        },
    ),
    TaskV2(
        task_id="concurrency_sum",
        category="concurrency",
        mode="write",
        prompt_common=(
            "Implement two independent worker functions `fn worker_a() -> i32` (sum of primes in `2..=5000`) "
            "and `fn worker_b() -> i32` (sum of primes in `5001..=10000`), and `fn parallel_prime_sum() -> i32` "
            "that spawns BOTH workers concurrently, joins both handles, and returns their sum.\n"
            "Omit `main`; a verifier `main` will be appended."
        ),
        language_notes={
            "Sting": "Use `let h1 = spawn worker_a(); let h2 = spawn worker_b(); join(h1) + join(h2)`. Spawned functions must take no args and return `i32`.",
            "Rust": "Use `std::thread::spawn(worker_a)` and `.join().unwrap()`. No external crates.",
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
    TaskV2(
        task_id="multifile_ledger",
        category="multi_file",
        mode="multifile",
        prompt_common=(
            "Implement a 2-file module `ledger` (`ledger.sting` / `ledger.rs`) exporting:\n"
            "- `pub struct Account { pub id: i32, pub balance: i64 }` (Sting: `pub struct Account { id: i32, balance: i64 }`)\n"
            "- `pub fn transfer(from: &mut Account, to: &mut Account, amount: i64) -> i32` returning:\n"
            "  - `-1` if `amount <= 0`\n"
            "  - `-2` if `from.id == to.id`\n"
            "  - `-3` if `from.balance < amount`\n"
            "  - `0` on success (debits `from`, credits `to`, conserving total balance!)\n"
            "Omit `main`; a verifier root file with `mod ledger;` will be used."
        ),
        language_notes={
            "Sting": "Do NOT write `pub` on struct fields (Sting structs export fields automatically). Mark `pub fn transfer(...)` and `pub copy struct Account` (or `pub struct Account`).",
            "Rust": "Use `pub struct Account { pub id: i32, pub balance: i64 }` and `pub fn transfer(...)`.",
        },
        expected_stdout={"Sting": "OK", "Rust": "OK"},
    ),
]

# Pre-flight verifier harnesses appended to submitted code during grading.
VERIFIERS: Dict[str, Dict[str, str]] = {
    "backend_kv_quota": {
        "Sting": r'''
fn main() -> i32 {
    let mut st = KvStore::new(2);
    assert(st.put(0, 1, 10) == -1);
    assert(st.get(0, 1).status == -1);
    assert(st.delete(-1, 1) == -1);
    assert(st.owner_count(0) == -1);
    assert(st.put(1, 10, 100) == 0);
    assert(st.put(1, 11, 110) == 0);
    assert(st.put(1, 12, 120) == -6); // per-owner quota exceeded
    assert(st.put(1, 10, 200) == 0);  // update existing does NOT violate quota
    assert(st.get(1, 10) == KvResult { status: 0, value: 200, version: 2 });
    assert(st.get(2, 10).status == -3);
    assert(st.put(2, 10, 999) == -4);
    assert(st.delete(2, 10) == -3);
    assert(st.owner_count(1) == 2);
    assert(st.delete(1, 11) == 0);
    assert(st.put(1, 12, 120) == 0);
    for k in 20..26 { assert(st.put(2, k, k) == 0 || k >= 22); }
    let mut full = KvStore::new(8);
    for k in 0..8 { assert(full.put(9, k, k * 2) == 0); }
    assert(full.put(9, 99, 1) == -2);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn main() {
    let mut st = KvStore::new(2);
    assert_eq!(st.put(0, 1, 10), -1);
    assert_eq!(st.get(0, 1).status, -1);
    assert_eq!(st.delete(-1, 1), -1);
    assert_eq!(st.owner_count(0), -1);
    assert_eq!(st.put(1, 10, 100), 0);
    assert_eq!(st.put(1, 11, 110), 0);
    assert_eq!(st.put(1, 12, 120), -6);
    assert_eq!(st.put(1, 10, 200), 0);
    assert_eq!(st.get(1, 10), KvResult { status: 0, value: 200, version: 2 });
    assert_eq!(st.get(2, 10).status, -3);
    assert_eq!(st.put(2, 10, 999), -4);
    assert_eq!(st.delete(2, 10), -3);
    assert_eq!(st.owner_count(1), 2);
    assert_eq!(st.delete(1, 11), 0);
    assert_eq!(st.put(1, 12, 120), 0);
    for k in 20..26 { let rc = st.put(2, k, k); assert!(rc == 0 || k >= 22); }
    let mut full = KvStore::new(8);
    for k in 0..8 { assert_eq!(full.put(9, k, k * 2), 0); }
    assert_eq!(full.put(9, 99, 1), -2);
    print!("OK");
}
''',
    },
    "http_header_check": {
        "Sting": r'''
fn main() -> i32 {
    assert(validate_content_length("0", 1024) == 0);
    assert(validate_content_length("42", 1024) == 42);
    assert(validate_content_length("1024", 1024) == 1024);
    assert(validate_content_length("1025", 1024) == -3);
    assert(validate_content_length("", 1024) == -1);
    assert(validate_content_length(" 42", 1024) == -1);
    assert(validate_content_length("42 ", 1024) == -1);
    assert(validate_content_length("+42", 1024) == -1);
    assert(validate_content_length("-1", 1024) == -1);
    assert(validate_content_length("42\r\nX-Inject: 1", 1024) == -1);
    assert(validate_content_length("9223372036854775807", 9223372036854775807) == 9223372036854775807);
    assert(validate_content_length("9223372036854775808", 9223372036854775807) == -2);
    assert(validate_content_length("10", -1) == -3);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn main() {
    assert_eq!(validate_content_length("0", 1024), 0);
    assert_eq!(validate_content_length("42", 1024), 42);
    assert_eq!(validate_content_length("1024", 1024), 1024);
    assert_eq!(validate_content_length("1025", 1024), -3);
    assert_eq!(validate_content_length("", 1024), -1);
    assert_eq!(validate_content_length(" 42", 1024), -1);
    assert_eq!(validate_content_length("42 ", 1024), -1);
    assert_eq!(validate_content_length("+42", 1024), -1);
    assert_eq!(validate_content_length("-1", 1024), -1);
    assert_eq!(validate_content_length("42\r\nX-Inject: 1", 1024), -1);
    assert_eq!(validate_content_length("9223372036854775807", i64::MAX), i64::MAX);
    assert_eq!(validate_content_length("9223372036854775808", i64::MAX), -2);
    assert_eq!(validate_content_length("10", -1), -3);
    print!("OK");
}
''',
    },
    "binary_bmp32": {
        "Sting": r'''
fn mk_bmp(len: i32, bpp: u32, w: u32, h: u32) -> Buf {
    let b = buf_new(len);
    for _ in 0..len { b.push(0); }
    b.set(0, 0x42); b.set(1, 0x4D);
    b.put_u32_le(2, len as u32); b.put_u32_le(10, 54); b.put_u32_le(14, 40);
    b.put_u32_le(18, w); b.put_u32_le(22, h);
    b.put_u16_le(26, 1); b.put_u16_le(28, bpp);
    b
}
fn main() -> i32 {
    let b24 = mk_bmp(78, 24, 3, 2);
    defer { b24.free(); }
    assert(parse_bmp(b24) == BmpInfo { status: 0, width: 3, height: 2, bpp: 24, stride: 12, pixel_bytes: 24, pixel_offset: 54 });
    let b32 = mk_bmp(78, 32, 3, 2);
    defer { b32.free(); }
    assert(parse_bmp(b32) == BmpInfo { status: 0, width: 3, height: 2, bpp: 32, stride: 12, pixel_bytes: 24, pixel_offset: 54 });
    let b32b = mk_bmp(70, 32, 2, 2);
    defer { b32b.free(); }
    assert(parse_bmp(b32b) == BmpInfo { status: 0, width: 2, height: 2, bpp: 32, stride: 8, pixel_bytes: 16, pixel_offset: 54 });
    let b16 = mk_bmp(78, 16, 3, 2);
    defer { b16.free(); }
    assert(parse_bmp(b16).status == 4);
    b24.set(0, 0);
    assert(parse_bmp(b24).status == 1);
    b24.set(0, 0x42);
    b24.put_u32_le(2, 77);
    assert(parse_bmp(b24).status == 8);
    b24.put_u32_le(2, 79);
    assert(parse_bmp(b24).status == 2);
    let ov = mk_bmp(60, 32, 100000, 100000);
    defer { ov.free(); }
    assert(parse_bmp(ov).status == 5);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn mk_bmp(len: usize, bpp: u16, w: u32, h: u32) -> Vec<u8> {
    let mut b = vec![0u8; len];
    b[0] = b'B'; b[1] = b'M';
    b[2..6].copy_from_slice(&(len as u32).to_le_bytes());
    b[10..14].copy_from_slice(&54u32.to_le_bytes());
    b[14..18].copy_from_slice(&40u32.to_le_bytes());
    b[18..22].copy_from_slice(&w.to_le_bytes());
    b[22..26].copy_from_slice(&h.to_le_bytes());
    b[26..28].copy_from_slice(&1u16.to_le_bytes());
    b[28..30].copy_from_slice(&bpp.to_le_bytes());
    b
}
fn main() {
    let mut b24 = mk_bmp(78, 24, 3, 2);
    assert_eq!(parse_bmp(&b24), BmpInfo { status: 0, width: 3, height: 2, bpp: 24, stride: 12, pixel_bytes: 24, pixel_offset: 54 });
    let b32 = mk_bmp(78, 32, 3, 2);
    assert_eq!(parse_bmp(&b32), BmpInfo { status: 0, width: 3, height: 2, bpp: 32, stride: 12, pixel_bytes: 24, pixel_offset: 54 });
    let b32b = mk_bmp(70, 32, 2, 2);
    assert_eq!(parse_bmp(&b32b), BmpInfo { status: 0, width: 2, height: 2, bpp: 32, stride: 8, pixel_bytes: 16, pixel_offset: 54 });
    let b16 = mk_bmp(78, 16, 3, 2);
    assert_eq!(parse_bmp(&b16).status, 4);
    b24[0] = 0;
    assert_eq!(parse_bmp(&b24).status, 1);
    b24[0] = b'B';
    b24[2..6].copy_from_slice(&77u32.to_le_bytes());
    assert_eq!(parse_bmp(&b24).status, 8);
    b24[2..6].copy_from_slice(&79u32.to_le_bytes());
    assert_eq!(parse_bmp(&b24).status, 2);
    let ov = mk_bmp(60, 32, 100000, 100000);
    assert_eq!(parse_bmp(&ov).status, 5);
    print!("OK");
}
''',
    },
    "math_rat_gcd": {
        "Sting": r'''
fn main() -> i32 {
    assert(match rat_new(1, 0) { None => 1, Some(_) => 0 });
    let a = match rat_new(2, -4) { Some(r) => r, None => return 1 };
    let b = match rat_new(1, 3) { Some(r) => r, None => return 2 };
    assert(a.num == -1 && a.den == 2);
    let s = match rat_add(a, b) { Some(r) => r, None => return 3 };
    assert(s.num == -1 && s.den == 6);
    let c = match rat_new(-1, 6) { Some(r) => r, None => return 4 };
    assert(rat_eq(s, c) == 1);
    assert(rat_eq(s, a) == 0);
    let z = match rat_new(0, -9) { Some(r) => r, None => return 5 };
    assert(z.num == 0 && z.den == 1);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn main() {
    assert!(rat_new(1, 0).is_none());
    let a = rat_new(2, -4).unwrap();
    let b = rat_new(1, 3).unwrap();
    assert_eq!((a.num, a.den), (-1, 2));
    let s = rat_add(a, b).unwrap();
    assert_eq!((s.num, s.den), (-1, 6));
    let c = rat_new(-1, 6).unwrap();
    assert!(rat_eq(s, c));
    assert!(!rat_eq(s, a));
    let z = rat_new(0, -9).unwrap();
    assert_eq!((z.num, z.den), (0, 1));
    print!("OK");
}
''',
    },
    "debug_framing": {
        "Sting": r'''
fn mk(len: i32, ver: i32, actual_extra: i32) -> Buf {
    let b = buf_new(6 + len + actual_extra);
    for _ in 0..6 { b.push(0); }
    b.set(0, 0x53); b.set(1, 0x54); b.set(2, ver);
    b.put_u16_le(4, len as u32);
    for _ in 0..(len + actual_extra) { b.push(0xAA); }
    b
}
fn main() -> i32 {
    let empty = mk(0, 1, 0); defer { empty.free(); }
    assert(parse_frame(empty) == 0);
    let ok = mk(300, 1, 0); defer { ok.free(); }
    assert(parse_frame(ok) == 300);
    let short_h = buf_new(5); defer { short_h.free(); }
    for _ in 0..5 { short_h.push(0); }
    assert(parse_frame(short_h) == -1);
    let bad_m = mk(4, 1, 0); defer { bad_m.free(); }
    bad_m.set(1, 0);
    assert(parse_frame(bad_m) == -2);
    let bad_v = mk(4, 2, 0); defer { bad_v.free(); }
    assert(parse_frame(bad_v) == -3);
    let trunc = mk(10, 1, -1); defer { trunc.free(); }
    assert(parse_frame(trunc) == -4);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn mk(len: usize, ver: u8, actual_len: usize) -> Vec<u8> {
    let mut b = vec![0u8; 6 + actual_len];
    b[0] = 0x53; b[1] = 0x54; b[2] = ver;
    b[4..6].copy_from_slice(&(len as u16).to_le_bytes());
    b
}
fn main() {
    assert_eq!(parse_frame(&mk(0, 1, 0)), 0);
    assert_eq!(parse_frame(&mk(300, 1, 300)), 300);
    assert_eq!(parse_frame(&[0u8; 5]), -1);
    let mut bad_m = mk(4, 1, 4); bad_m[1] = 0;
    assert_eq!(parse_frame(&bad_m), -2);
    assert_eq!(parse_frame(&mk(4, 2, 4)), -3);
    assert_eq!(parse_frame(&mk(10, 1, 9)), -4);
    print!("OK");
}
''',
    },
    "refactor_impl": {
        "Sting": r'''
fn main() -> i32 {
    let mut v = Vec2::new(-3, 4);
    assert(v.manhattan() == 7);
    v.scale(2);
    assert(v.x == -6 && v.y == 8);
    let w = Vec2::new(5, 1);
    assert(v.dot(&w) == -22);
    assert(v.manhattan() == 14);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn main() {
    let mut v = Vec2::new(-3, 4);
    assert_eq!(v.manhattan(), 7);
    v.scale(2);
    assert_eq!((v.x, v.y), (-6, 8));
    let w = Vec2::new(5, 1);
    assert_eq!(v.dot(&w), -22);
    assert_eq!(v.manhattan(), 14);
    print!("OK");
}
''',
    },
    "concurrency_sum": {
        "Sting": r'''
fn main() -> i32 {
    // Sum of all primes <= 10,000 is 5,736,396
    assert(parallel_prime_sum() == 5736396);
    print_str("OK");
    0
}
''',
        "Rust": r'''
fn main() {
    assert_eq!(parallel_prime_sum(), 5736396);
    print!("OK");
}
''',
    },
    "multifile_ledger": {
        "Sting": r'''
mod ledger;
fn main() -> i32 {
    let mut a = ledger::Account { id: 1, balance: 100 };
    let mut b = ledger::Account { id: 2, balance: 50 };
    assert(ledger::transfer(&mut a, &mut b, 0) == -1);
    assert(ledger::transfer(&mut a, &mut b, -5) == -1);
    let mut a_copy = ledger::Account { id: 1, balance: 100 };
    assert(ledger::transfer(&mut a, &mut a_copy, 10) == -2);
    assert(ledger::transfer(&mut a, &mut b, 101) == -3);
    assert(ledger::transfer(&mut a, &mut b, 40) == 0);
    assert(a.balance == 60 && b.balance == 90);
    print_str("OK");
    0
}
''',
        "Rust": r'''
mod ledger;
fn main() {
    let mut a = ledger::Account { id: 1, balance: 100 };
    let mut b = ledger::Account { id: 2, balance: 50 };
    assert_eq!(ledger::transfer(&mut a, &mut b, 0), -1);
    assert_eq!(ledger::transfer(&mut a, &mut b, -5), -1);
    let mut a_copy = a;
    assert_eq!(ledger::transfer(&mut a, &mut a_copy, 10), -2);
    assert_eq!(ledger::transfer(&mut a, &mut b, 101), -3);
    assert_eq!(ledger::transfer(&mut a, &mut b, 40), 0);
    assert_eq!((a.balance, b.balance), (60, 90));
    print!("OK");
}
''',
    },
}
