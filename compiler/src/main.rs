use std::env;
use std::path::PathBuf;
use std::process;

enum ErrorFormat {
    Human,
    Json,
}

fn usage() -> String {
    "sting — compile a .sting file to a native Windows executable\n\n\
     Usage:\n\
       sting [--backend=c|cranelift] [--target=native|wasm32] [--debug|-O0|--release|-O3] [--error-format=human|json] <input.sting> [-o <output.exe>]\n\
       sting check [--error-format=human|json] <input.sting>\n\
       sting run [--backend=c|cranelift] [--debug|-O0|--release|-O3] <input.sting> [-o <output.exe>]\n\
       sting test [--changed] [--backend=c|cranelift] [--debug|-O0|--release|-O3] <input.sting> [-o <output.exe>]\n\
       sting bench [--iters N] [--warmup W] [--release|--debug] [--json] <input.sting>\n\
       sting obj [--freestanding] <input.sting> [-o <output.obj>]\n\
       sting proof <file.proof> [--budget N] [--timeout-ms N] [--certify]\n\
       sting lsp\n\
       sting pkg <init|check|lock|verify|build|run|test> [dir]\n\
       sting doc <input.sting> [-o <out.md>]\n\
       sting fix [--dry-run] <input.sting>\n\
       sting [--link-obj <extra.obj>]... <input.sting> [-o <output.exe>]\n\
       sting fmt [--check] [--drop-comments] <input.sting>\n\
       sting --version\n\
     \n\
     Default backend is C (`cl.exe` on Windows, `cc` on Unix) at `-O2`.\n\
     `--debug` / `-O0` disables optimization for debugging.\n\
     `--release` / `-O3` enables `-O3` on Unix (`/O2` on Windows).\n\
     `--backend=cranelift` is optional and incomplete.\n\
     Default diagnostics are human (`error:` plus file:line:col).\n\
     `--error-format=json` prints one JSON object per diagnostic on stderr.\n\
     `sting check` lexes, parses and type-checks only; it writes no executable.\n\
     `sting run` compiles (or reuses the cached executable) and runs it, returning its exit code.\n\
     `sting test` compiles and runs; it succeeds only when the program exits 0.\n\
     `sting obj` builds a C-callable COFF object (main optional); `--freestanding`\n\
     restricts it to pure i32 functions with no hosted runtime or imports.\n\
     `--link-obj` passes extra COFF objects (C helpers for extern \"C\") to the C link step.\n\
     `sting proof` checks a replayable exact-integer proof certificate (`sting proof --help`).\n\
     `sting fmt` rewrites the file to canonical form (refuses comment loss by default);\n\
     `--check` verifies formatting without modifying the file and exits 1 on diff.\n\
     Incremental compile reuses the exe when source bytes, backend, compiler id and exe bytes match.\n"
        .to_string()
}

fn parse_backend(name: &str) -> sting::Backend {
    match sting::Backend::parse(name) {
        Some(b) => b,
        None => {
            eprintln!("error: unknown backend `{name}`; expected `c` or `cranelift`");
            process::exit(1);
        }
    }
}

fn emit_err(err: &sting::diag::CompileError, format: &ErrorFormat) {
    match format {
        ErrorFormat::Human => err.emit(),
        ErrorFormat::Json => err.emit_json(),
    }
}

fn main() {
    #[cfg(windows)]
    if let Ok(handle) = std::thread::Builder::new()
        .name("sting-main".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(run_main)
    {
        if let Err(payload) = handle.join() {
            std::panic::resume_unwind(payload);
        }
        return;
    }
    run_main();
}

fn run_main() {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.first().map(|s| s.as_str()) == Some("proof") {
        process::exit(sting::proof::run_cli(&raw_args[1..]));
    }
    if raw_args.first().map(|s| s.as_str()) == Some("lsp") {
        process::exit(sting::lsp::run_stdio());
    }
    if raw_args.first().map(|s| s.as_str()) == Some("pkg") {
        process::exit(sting::pkg::run_cli(&raw_args[1..]));
    }
    if raw_args.first().map(|s| s.as_str()) == Some("doc") {
        process::exit(sting::doc::run_cli(&raw_args[1..]));
    }
    if raw_args.first().map(|s| s.as_str()) == Some("bench") {
        process::exit(run_bench_cli(&raw_args[1..]));
    }
    if raw_args.first().map(|s| s.as_str()) == Some("fix") {
        process::exit(run_fix_cli(&raw_args[1..]));
    }
    let mut args = raw_args.into_iter();
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut error_format = ErrorFormat::Human;
    let mut backend = sting::Backend::C;
    let mut target_wasm = false;
    let mut opt_level = sting::OptLevel::Default;
    let mut fmt = false;
    let mut drop_comments = false;
    let mut fmt_check = false;
    let mut check = false;
    let mut run = false;
    let mut test_mode = false;
    let mut changed = false;
    let mut obj = false;
    let mut freestanding = false;
    let mut experimental_pco = false;
    let mut link_objs: Vec<PathBuf> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return;
            }
            "-V" | "--version" => {
                println!("sting {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "fmt" if input.is_none() && !fmt && !check && !run && !test_mode && !obj => {
                fmt = true;
            }
            "check" if input.is_none() && !fmt && !check && !run && !test_mode && !obj => {
                check = true;
            }
            "run" if input.is_none() && !fmt && !check && !run && !test_mode && !obj => {
                run = true;
            }
            "test" if input.is_none() && !fmt && !check && !run && !test_mode && !obj => {
                test_mode = true;
            }
            "obj" if input.is_none() && !fmt && !check && !run && !test_mode && !obj => {
                obj = true;
            }
            "--drop-comments" => drop_comments = true,
            "--check" => fmt_check = true,
            "--changed" => changed = true,
            "--freestanding" => freestanding = true,
            "--experimental-pco" => experimental_pco = true,
            "--debug" | "-O0" => opt_level = sting::OptLevel::Debug,
            "-O2" => opt_level = sting::OptLevel::Default,
            "--release" | "-O3" => opt_level = sting::OptLevel::Release,
            "--link-obj" => {
                let path = args.next().unwrap_or_else(|| {
                    eprintln!("error: `--link-obj` requires an object path");
                    process::exit(1);
                });
                link_objs.push(PathBuf::from(path));
            }
            "-o" => {
                let path = args.next().unwrap_or_else(|| {
                    eprintln!("error: `-o` requires an output path");
                    process::exit(1);
                });
                output = Some(PathBuf::from(path));
            }
            "--backend" => {
                let val = args.next().unwrap_or_else(|| {
                    eprintln!("error: `--backend` requires `c` or `cranelift`");
                    process::exit(1);
                });
                backend = parse_backend(&val);
            }
            "--backend=cranelift" => backend = parse_backend("cranelift"),
            other if other.starts_with("--backend=") => {
                backend = parse_backend(other.trim_start_matches("--backend="));
            }
            "--target=native" => target_wasm = false,
            "--target=wasm32" => target_wasm = true,
            other if other.starts_with("--target=") => {
                eprintln!(
                    "error: unknown target `{}`; expected `native` or `wasm32`",
                    other.trim_start_matches("--target=")
                );
                process::exit(1);
            }
            "--error-format=json" => error_format = ErrorFormat::Json,
            "--error-format=human" => error_format = ErrorFormat::Human,
            other if other.starts_with("--error-format=") => {
                eprintln!(
                    "error: unknown error format `{}`; expected `human` or `json`",
                    other.trim_start_matches("--error-format=")
                );
                process::exit(1);
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown flag `{other}`");
                eprint!("{}", usage());
                process::exit(1);
            }
            other => {
                if input.is_some() {
                    eprintln!("error: unexpected extra argument `{other}`");
                    process::exit(1);
                }
                input = Some(PathBuf::from(other));
            }
        }
    }

    let Some(input) = input else {
        eprint!("{}", usage());
        process::exit(1);
    };

    if drop_comments && !fmt {
        eprintln!("error: --drop-comments requires fmt");
        std::process::exit(1);
    }
    if fmt {
        if fmt_check {
            match sting::fmt::check_file(&input) {
                Ok(true) => {}
                Ok(false) => {
                    eprintln!("error: {} is not formatted", input.display());
                    process::exit(1);
                }
                Err(err) => {
                    emit_err(&err, &error_format);
                    process::exit(1);
                }
            }
            return;
        }
        match sting::fmt::format_file_with_options(&input, drop_comments) {
            Ok(_) => {}
            Err(err) => {
                emit_err(&err, &error_format);
                process::exit(1);
            }
        }
        return;
    }

    if fmt_check {
        eprintln!("error: `--check` is valid only with `sting fmt`");
        process::exit(1);
    }

    if check {
        if let Err(err) = sting::check_file(&input) {
            emit_err(&err, &error_format);
            process::exit(1);
        }
        return;
    }

    if obj {
        let output = output.unwrap_or_else(|| {
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("out");
            PathBuf::from(stem).with_extension("obj")
        });
        if let Err(err) = sting::compile_object_file(&input, &output, freestanding) {
            emit_err(&err, &error_format);
            if output.exists() {
                let _ = std::fs::remove_file(&output);
            }
            process::exit(1);
        }
        return;
    }

    if freestanding && !obj {
        eprintln!("error: `--freestanding` is valid only with `sting obj`");
        process::exit(1);
    }

    if target_wasm {
        if run || test_mode || obj || fmt || check {
            eprintln!("error: `--target=wasm32` cannot be combined with `run`/`test`/`obj`/`fmt`/`check`");
            process::exit(1);
        }
        let output = output.unwrap_or_else(|| {
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("out");
            PathBuf::from(stem).with_extension("wasm")
        });
        match sting::compile_wasm_file(&input, &output, opt_level) {
            Ok(sting::link::WasmKind::Module) => {}
            Ok(sting::link::WasmKind::Object) => {
                eprintln!("note: wasm-ld unavailable; emitted wasm32 object {}", output.display());
            }
            Err(err) => {
                emit_err(&err, &error_format);
                if output.exists() {
                    let _ = std::fs::remove_file(&output);
                }
                process::exit(1);
            }
        }
        return;
    }

    if changed && !test_mode {
        eprintln!("error: `--changed` is valid only with `sting test`");
        process::exit(1);
    }

    let output = match output {
        #[cfg(windows)]
        Some(p) if p.extension().is_none() => p.with_extension("exe"),
        Some(p) => p,
        None if run || test_mode => {
            // `run`/`test` without `-o` keep their cached executable in the
            // temp directory instead of leaving artifacts in the caller's cwd.
            let stem = input
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("main");
            env::temp_dir().join(format!("sting-run-{stem}.exe"))
        }
        None => sting::default_output_path(&input),
    };

    let test_cache_key = sting::cache_key(backend, opt_level, experimental_pco);
    if test_mode && changed && !experimental_pco && link_objs.is_empty() {
        if matches!(sting::inc::try_reuse_test_pass(&input, &output, &test_cache_key), Ok(true)) {
            println!("cached pass: {}", input.display());
            return;
        }
    }

    let build_result = if link_objs.is_empty() {
        sting::compile_file_with_opt_pco(&input, &output, backend, opt_level, experimental_pco)
    } else {
        sting::compile_file_with_objs_opt(&input, &output, backend, &link_objs, opt_level)
            .map(|_| sting::CompileStatus::Built)
    };
    match build_result {
        Ok(sting::CompileStatus::Built) => {}
        Ok(sting::CompileStatus::Reused) => {
            eprintln!("note: incremental: reused {}", output.display());
        }
        Err(err) => {
            if test_mode {
                sting::inc::remove_test_pass(&output);
            }
            emit_err(&err, &error_format);
            if output.exists() {
                let _ = std::fs::remove_file(&output);
            }
            process::exit(1);
        }
    }

    if run || test_mode {
        // A relative `-o` path is not resolved by CreateProcess; hand the
        // child an absolute path.
        let run_path = output.canonicalize().unwrap_or_else(|_| output.clone());
        let status = match process::Command::new(&run_path).status() {
            Ok(s) => s,
            Err(e) => {
                if test_mode {
                    sting::inc::remove_test_pass(&output);
                }
                eprintln!("error: cannot run {}: {e}", output.display());
                process::exit(1);
            }
        };
        let code = status.code().unwrap_or(1);
        if test_mode {
            if code == 0 && !experimental_pco && link_objs.is_empty() {
                let files = sting::inc::recorded_files(&output)
                    .unwrap_or_else(|| vec![input.clone()]);
                let _ = sting::inc::store_test_pass(&input, &output, &files, &test_cache_key);
            } else if code != 0 {
                sting::inc::remove_test_pass(&output);
                eprintln!("error: test program {} exited with {code}", input.display());
            }
        }
        process::exit(code);
    }
}

fn run_bench_cli(args: &[String]) -> i32 {
    let mut iters: usize = 15;
    let mut warmup: usize = 3;
    let mut opt = sting::OptLevel::Release;
    let mut json = false;
    let mut input: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--release" | "-O3" => opt = sting::OptLevel::Release,
            "--debug" | "-O0" => opt = sting::OptLevel::Debug,
            "-O2" => opt = sting::OptLevel::Default,
            "--json" => json = true,
            "--iters" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    eprintln!("error: `--iters` requires a positive integer");
                    return 1;
                };
                if v == 0 || v > 10_000 {
                    eprintln!("error: `--iters` must be in 1..=10000");
                    return 1;
                }
                iters = v;
            }
            "--warmup" => {
                i += 1;
                let Some(v) = args.get(i).and_then(|s| s.parse::<usize>().ok()) else {
                    eprintln!("error: `--warmup` requires a non-negative integer");
                    return 1;
                };
                if v > 1_000 {
                    eprintln!("error: `--warmup` must be in 0..=1000");
                    return 1;
                }
                warmup = v;
            }
            a if a.starts_with('-') => {
                eprintln!("error: unknown flag `{a}` for `sting bench`");
                return 1;
            }
            p if input.is_none() => input = Some(PathBuf::from(p)),
            extra => {
                eprintln!("error: unexpected extra argument `{extra}`");
                return 1;
            }
        }
        i += 1;
    }
    let Some(input) = input else {
        eprintln!("Usage: sting bench [--iters N] [--warmup W] [--release|--debug] [--json] <input.sting>");
        return 1;
    };
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("bench");
    let exe_ext = if cfg!(windows) { ".exe" } else { "" };
    let out_exe = env::temp_dir().join(format!("sting-bench-{stem}-{}{exe_ext}", process::id()));
    if let Err(err) = sting::compile_file_with_opt_pco(&input, &out_exe, sting::Backend::C, opt, false) {
        err.emit();
        let _ = std::fs::remove_file(&out_exe);
        return 1;
    }
    let run_path = out_exe.canonicalize().unwrap_or_else(|_| out_exe.clone());
    for _ in 0..warmup {
        match process::Command::new(&run_path).status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("error: benchmark warmup exited with {}", s.code().unwrap_or(1));
                let _ = std::fs::remove_file(&out_exe);
                return 1;
            }
            Err(e) => {
                eprintln!("error: cannot run benchmark: {e}");
                let _ = std::fs::remove_file(&out_exe);
                return 1;
            }
        }
    }
    let mut samples_ms: Vec<f64> = Vec::with_capacity(iters);
    for _ in 0..iters {
        let t0 = std::time::Instant::now();
        match process::Command::new(&run_path).status() {
            Ok(s) if s.success() => {}
            Ok(s) => {
                eprintln!("error: benchmark run exited with {}", s.code().unwrap_or(1));
                let _ = std::fs::remove_file(&out_exe);
                return 1;
            }
            Err(e) => {
                eprintln!("error: cannot run benchmark: {e}");
                let _ = std::fs::remove_file(&out_exe);
                return 1;
            }
        }
        samples_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let _ = std::fs::remove_file(&out_exe);
    samples_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = samples_ms.len();
    let min_ms = samples_ms[0];
    let max_ms = samples_ms[n - 1];
    let mean_ms: f64 = samples_ms.iter().sum::<f64>() / (n as f64);
    let median_ms = if n % 2 == 1 {
        samples_ms[n / 2]
    } else {
        (samples_ms[n / 2 - 1] + samples_ms[n / 2]) * 0.5
    };
    let p25 = samples_ms[n / 4];
    let p75 = samples_ms[(n * 3) / 4];
    let iqr_ms = p75 - p25;
    if json {
        println!(
            "{{\"file\":{},\"iters\":{iters},\"warmup\":{warmup},\"min_ms\":{min_ms:.3},\"median_ms\":{median_ms:.3},\"mean_ms\":{mean_ms:.3},\"iqr_ms\":{iqr_ms:.3},\"max_ms\":{max_ms:.3}}}",
            sting::diag::json_string(&input.display().to_string())
        );
    } else {
        println!(
            "bench {} (iters={iters}, warmup={warmup}): min={min_ms:.3}ms median={median_ms:.3}ms mean={mean_ms:.3}ms iqr={iqr_ms:.3}ms max={max_ms:.3}ms",
            input.display()
        );
    }
    0
}

fn run_fix_cli(args: &[String]) -> i32 {
    let mut dry_run = false;
    let mut input: Option<PathBuf> = None;
    for a in args {
        match a.as_str() {
            "--dry-run" => dry_run = true,
            "-h" | "--help" => {
                println!("Usage: sting fix [--dry-run] <input.sting>");
                return 0;
            }
            s if s.starts_with('-') => {
                eprintln!("error: unknown flag `{s}` for `sting fix`");
                return 1;
            }
            _ if input.is_none() => input = Some(PathBuf::from(a)),
            _ => {
                eprintln!("error: unexpected extra argument `{a}` for `sting fix`");
                return 1;
            }
        }
    }
    let Some(path) = input else {
        eprintln!("error: `sting fix` requires an input file");
        return 1;
    };
    let file_str = path.display().to_string();
    let orig = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{file_str}`: {e}");
            return 1;
        }
    };
    let mut cur = orig.clone();
    let mut applied = 0usize;
    for _ in 0..8 {
        match sting::check_source_in(&file_str, &cur, path.parent()) {
            Ok(_) => {
                if applied > 0 && !dry_run {
                    if let Err(e) = std::fs::write(&path, &cur) {
                        eprintln!("error: cannot write `{file_str}`: {e}");
                        return 1;
                    }
                }
                if applied == 0 {
                    println!("no fixes needed: {file_str}");
                } else if dry_run {
                    println!("dry-run: {applied} fix(es) would be applied to {file_str}");
                } else {
                    println!("applied {applied} fix(es) to {file_str}");
                }
                return 0;
            }
            Err(err) => {
                let Some(fix) = &err.fix else {
                    if applied > 0 && !dry_run {
                        let _ = std::fs::write(&path, &cur);
                    }
                    err.emit();
                    return 1;
                };
                let s = fix.start as usize;
                let e = fix.end as usize;
                if err.file != file_str
                    || s > e
                    || e > cur.len()
                    || !cur.is_char_boundary(s)
                    || !cur.is_char_boundary(e)
                {
                    err.emit();
                    return 1;
                }
                cur.replace_range(s..e, &fix.replacement);
                applied += 1;
                if dry_run {
                    println!("would fix: {}", fix.label);
                } else {
                    println!("fix: {}", fix.label);
                }
            }
        }
    }
    if applied > 0 && !dry_run {
        let _ = std::fs::write(&path, &cur);
    }
    eprintln!("error: exceeded maximum fix passes (8) on `{file_str}`");
    1
}
