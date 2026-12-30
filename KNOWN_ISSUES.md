# Known limitations in Sting 1.0.0

## Platform and build

- Linux x86-64 is the verified release host. Native MSVC tests are configured in [CI](.github/workflows/ci.yml) and remain unverified. Windows HTTPS requires OpenSSL headers, import libraries and runtime DLLs. Set `OPENSSL_DIR` for a conventional `include` and `lib` installation.
- The seed has zero default external Cargo dependencies. Hosted output still needs a C11 compiler and platform libraries. HTTPS requires OpenSSL 3. Cranelift, WebAssembly, freestanding output and Stage 2 each implement subsets.
- The optional Unix function cache accepts a private absolute `STING_FUNC_CACHE` directory. Only eligible scalar functions are split. There is no automatic eviction. The [v1 edit benchmark](bench/suite/RESULTS_V1.md) measured a slowdown.

## Source and tools

- Type aliases are parser-level abbreviations for later annotations. Public, forward and generic aliases are unsupported. Stage 2 does not implement the entire seed module and alias frontend.
- Interpolation accepts simple names. It does not parse arbitrary expressions or format specifications. Literal string and boolean alternatives require separate match arms. String matching requires a wildcard.
- The formatter has no comment-preserving printer. It refuses commented file rewrites by default. The editor returns no formatting edits for commented sources. Files using expanded aliases or standard module paths are left unchanged, so a successful formatting check on them may be a no-op.
- `sting fix` supports selected single-file edits including missing mutability and capabilities inside existing annotations. Review its preview. The parser and checker are still sensitive to very deep source nesting.
- Experimental proof-guided elimination is disabled by default. Regression checks cover arithmetic boundaries, mutation, deferred calls and cross-file offsets. They do not prove the whole optimizer sound.

## Ownership, concurrency and networking

- Returned borrows require a unique source. General lifetime parameters, references stored in aggregates and general closure escape analysis are incomplete. Stage 2 ownership handling remains conservative for named aliases.
- Buffer slots grow dynamically. Positive 32-bit IDs are never recycled during a process lifetime. Allocation fails after ID exhaustion or allocation failure. Slot synchronization does not serialize arbitrary reads and writes to the same payload. Join active users before freeing a buffer or channel. TCP and UDP still share a separate 64-slot socket table.
- Validated HTTP views borrow their backing strings. Keep owners alive. HTTPS returns status only. Socket timeouts do not bound DNS time or total elapsed time. Browser interaction is limited to controlled fixtures.
- One TSan process terminated without diagnostics during release testing. Five reruns of the same executable passed with `setarch -R`. The final sanitizer suite also passed. See [verification](PROGRESS.md).
