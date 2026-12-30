//! Phase 0 baseline harness.
//!
//! Official samples are wall times from `std::time::Instant` around
//! `std::process::Command` on an `.exe`. The shell is not on that path.
//! `cmd.exe` runs only while discovering the MSVC environment for `cl`.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

struct Args {
    self_test_only: bool,
    probe: bool,
    runs: usize,
    warmup: usize,
    date: Option<String>,
    out: Option<PathBuf>,
}

struct Spec {
    program: PathBuf,
    args: Vec<String>,
    cwd: PathBuf,
    env_replace: Option<Vec<(OsString, OsString)>>,
    extra_env: Vec<(String, String)>,
}

struct Workload {
    name: String,
    class: String,
    baseline: String,
    command: Vec<String>,
    cwd: String,
    notes: String,
    warmup_ns: Vec<u128>,
    samples_ns: Vec<u128>,
}

struct CCompiler {
    kind: String,
    program: PathBuf,
    version: String,
    env_replace: Option<Vec<(OsString, OsString)>>,
}

struct CSearch {
    compiler: Option<CCompiler>,
    notes: Vec<String>,
}

enum Capture {
    Output,
    Status,
}

fn main() {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        let _ = io::stderr().flush();
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    run_self_test()?;
    log("self-test passed");
    if args.self_test_only {
        return Ok(());
    }
    let date = args
        .date
        .clone()
        .ok_or_else(|| "--date YYYY-MM-DD is required".to_string())?;
    if date.len() != 10 || date.as_bytes().get(4) != Some(&b'-') || date.as_bytes().get(7) != Some(&b'-')
    {
        return Err(format!("--date must look like YYYY-MM-DD, got {date}"));
    }
    let (runs, warmup, official) = if args.probe {
        (1, 1, false)
    } else {
        if args.runs < 21 || args.runs % 2 == 0 {
            return Err("official runs must be an odd number >= 21".into());
        }
        if args.warmup < 1 {
            return Err("official runs require at least one excluded warmup".into());
        }
        (args.runs, args.warmup, true)
    };

    let fixtures = fixtures_dir()?;
    let work = prepare_work()?;
    log(&format!("work directory {}", work.display()));

    let (rustc, rustc_proxy, rustc_version) = resolve_rustc()?;
    let go = find_on_path("go").ok_or_else(|| "go.exe is not on PATH".to_string())?;
    let (go_code, go_version, go_err) = run_capture(&go, &["version"], None, None, &[])?;
    if go_code != 0 {
        return Err(format!("go version failed: {go_err}"));
    }
    let go_env_before = snapshot_go_env(&go)?;
    log(&format!("rustc {}", rustc.display()));
    log(&format!("go {}", go.display()));

    let c_search = discover_c(&fixtures, &work)?;
    match &c_search.compiler {
        Some(c) => log(&format!("c {} {}", c.kind, c.program.display())),
        None => log("c compiler: none of cl, clang, gcc, zig, or vswhere produced a working compiler"),
    }
    let c_compiler = c_search.compiler.as_ref();

    let mut workloads = Vec::new();

    let rust_compile = work.join("rust-compile");
    fs::create_dir_all(&rust_compile).map_err(|e| e.to_string())?;
    copy_fixture(&fixtures.join("hello.rs"), &rust_compile.join("hello.rs"))?;
    let rust_compile_args = vec![
        "-Cincremental=off".to_string(),
        "-Copt-level=0".to_string(),
        "-o".to_string(),
        "hello-rs-{n}.exe".to_string(),
        "hello.rs".to_string(),
    ];
    let rustc_for_compile = rustc.clone();
    let rust_compile_dir = rust_compile.clone();
    workloads.push(run_workload(
        "hello_compile_rust",
        "compile",
        "rustc",
        argv(&rustc, &rust_compile_args),
        &rust_compile,
        "Direct rustc, not the rustup proxy. opt-level 0 and incremental off are explicit. Other rustc flags stay at compiler defaults. Each sample is one rustc process and writes hello-rs-{n}.exe, where n is 0 for the warmup and 1..=runs for the samples. A distinct output file avoids a Windows lock on the previous exe. Stdout and stderr are piped so a failed compile keeps its diagnostic. The warmup binary is run once, untimed, to check that it prints hello.",
        warmup,
        runs,
        Capture::Output,
        move |index| {
            spec_command(&Spec {
                program: rustc_for_compile.clone(),
                args: vec![
                    "-Cincremental=off".to_string(),
                    "-Copt-level=0".to_string(),
                    "-o".to_string(),
                    format!("hello-rs-{index}.exe"),
                    "hello.rs".to_string(),
                ],
                cwd: rust_compile_dir.clone(),
                env_replace: None,
                extra_env: Vec::new(),
            })
        },
        || check_prints_hello(&rust_compile.join("hello-rs-0.exe")),
    )?);

    let go_compile = work.join("go-compile");
    fs::create_dir_all(&go_compile).map_err(|e| e.to_string())?;
    write_gomod(&go_compile, "phase0.hello")?;
    assert_go_recompiles(&go, &fixtures.join("hello.go"), &go_compile)?;
    let go_compile_args = vec![
        "build".to_string(),
        "-o".to_string(),
        "hello-go-{n}.exe".to_string(),
        ".".to_string(),
    ];
    let go_for_compile = go.clone();
    let go_compile_dir = go_compile.clone();
    let hello_go = fixtures.join("hello.go");
    workloads.push(run_workload(
        "hello_compile_go",
        "compile",
        "go",
        argv(&go, &go_compile_args),
        &go_compile,
        "go build of the hello fixture. Each sample rewrites hello.go with a unique // nonce comment before the timer starts, so the main package misses the build cache. The standard library stays in the existing GOCACHE. Each sample writes hello-go-{n}.exe. Child env sets CGO_ENABLED=0 and GOTOOLCHAIN=local. Stdout and stderr are piped. The warmup binary is run once, untimed, to check that it prints hello.",
        warmup,
        runs,
        Capture::Output,
        move |index| {
            write_go(&hello_go, &go_compile_dir.join("hello.go"), index)?;
            spec_command(&Spec {
                program: go_for_compile.clone(),
                args: vec![
                    "build".to_string(),
                    "-o".to_string(),
                    format!("hello-go-{index}.exe"),
                    ".".to_string(),
                ],
                cwd: go_compile_dir.clone(),
                env_replace: None,
                extra_env: go_child_env(),
            })
        },
        || check_prints_hello(&go_compile.join("hello-go-0.exe")),
    )?);

    if let Some(c) = c_compiler {
        let c_compile = work.join("c-compile");
        fs::create_dir_all(&c_compile).map_err(|e| e.to_string())?;
        copy_fixture(&fixtures.join("hello.c"), &c_compile.join("hello.c"))?;
        let c_command_args = c_args(&c.kind, "hello.c", "hello-c-{n}.exe", "hello-c-{n}.obj", "hello-c-{n}.pdb");
        let c_program = c.program.clone();
        let c_env = c.env_replace.clone();
        let c_dir = c_compile.clone();
        let c_kind = c.kind.clone();
        let c_kind_for_args = c.kind.clone();
        workloads.push(run_workload(
            "hello_compile_c",
            "compile",
            "c",
            argv(&c.program, &c_command_args),
            &c_compile,
            &format!(
                "{c_kind} compile of hello.c. Flags are fixed before the run. Each sample writes hello-c-{{n}}.exe. cl uses the environment captured from vcvars64.bat; that capture is not timed. Stdout and stderr are piped. The warmup binary is run once, untimed, to check that it prints hello."
            ),
            warmup,
            runs,
            Capture::Output,
            move |index| {
                spec_command(&Spec {
                    program: c_program.clone(),
                    args: c_args(
                        &c_kind_for_args,
                        "hello.c",
                        &format!("hello-c-{index}.exe"),
                        &format!("hello-c-{index}.obj"),
                        &format!("hello-c-{index}.pdb"),
                    ),
                    cwd: c_dir.clone(),
                    env_replace: c_env.clone(),
                    extra_env: Vec::new(),
                })
            },
            || check_prints_hello(&c_compile.join("hello-c-0.exe")),
        )?);
    }

    let rust_startup = work.join("rust-startup");
    fs::create_dir_all(&rust_startup).map_err(|e| e.to_string())?;
    copy_fixture(&fixtures.join("empty.rs"), &rust_startup.join("empty.rs"))?;
    let rust_startup_args = vec![
        "-Cincremental=off".to_string(),
        "-Copt-level=0".to_string(),
        "-Ctarget-feature=+crt-static".to_string(),
        "-o".to_string(),
        "empty-rs.exe".to_string(),
        "empty.rs".to_string(),
    ];
    build_once(
        &rustc,
        &rust_startup_args,
        &rust_startup,
        None,
        &[],
        "rust startup build",
    )?;
    let empty_rs = rust_startup.join("empty-rs.exe");
    check_exit_ok(&empty_rs)?;
    let rust_startup_dir = rust_startup.clone();
    let rust_startup_note = format!(
        "Wall time of the already-built empty Rust program, from Instant before CreateProcess until the child is reaped. Build command, not a sample: {}. One untimed functional spawn checks exit status, then one warmup spawn is excluded, then the measured spawns run. Standard I/O is null, so there are no pipes in the sample. This is process lifetime of an empty main, not kernel process-creation latency alone.",
        argv(&rustc, &rust_startup_args).join(" ")
    );
    workloads.push(run_workload(
        "process_startup_rust",
        "serial",
        "rust-static",
        argv(&empty_rs, &[]),
        &rust_startup,
        &rust_startup_note,
        warmup,
        runs,
        Capture::Status,
        move |_| {
            spec_command(&Spec {
                program: empty_rs.clone(),
                args: Vec::new(),
                cwd: rust_startup_dir.clone(),
                env_replace: None,
                extra_env: Vec::new(),
            })
        },
        || Ok(()),
    )?);

    let go_startup = work.join("go-startup");
    fs::create_dir_all(&go_startup).map_err(|e| e.to_string())?;
    write_gomod(&go_startup, "phase0.empty")?;
    write_go(&fixtures.join("empty.go"), &go_startup.join("empty.go"), 0)?;
    let go_startup_args = vec!["build".to_string(), "-o".to_string(), "empty-go.exe".to_string(), ".".to_string()];
    build_once(
        &go,
        &go_startup_args,
        &go_startup,
        None,
        &[("CGO_ENABLED", "0"), ("GOTOOLCHAIN", "local")],
        "go startup build",
    )?;
    let empty_go = go_startup.join("empty-go.exe");
    check_exit_ok(&empty_go)?;
    let go_startup_dir = go_startup.clone();
    workloads.push(run_workload(
        "process_startup_go",
        "serial",
        "go",
        argv(&empty_go, &[]),
        &go_startup,
        "Wall time of the already-built empty Go program. Built once with CGO_ENABLED=0 and GOTOOLCHAIN=local. The build is not a sample. One untimed functional spawn, one excluded warmup, then measured spawns. Standard I/O is null. With cgo disabled the Go runtime is statically linked and still imports Windows system DLLs.",
        warmup,
        runs,
        Capture::Status,
        move |_| {
            spec_command(&Spec {
                program: empty_go.clone(),
                args: Vec::new(),
                cwd: go_startup_dir.clone(),
                env_replace: None,
                extra_env: Vec::new(),
            })
        },
        || Ok(()),
    )?);

    if let Some(c) = c_compiler {
        let c_startup = work.join("c-startup");
        fs::create_dir_all(&c_startup).map_err(|e| e.to_string())?;
        copy_fixture(&fixtures.join("empty.c"), &c_startup.join("empty.c"))?;
        let c_args = c_args(&c.kind, "empty.c", "empty-c.exe", "empty-c.obj", "empty-c.pdb");
        build_once(
            &c.program,
            &c_args,
            &c_startup,
            c.env_replace.as_deref(),
            &[],
            "c startup build",
        )?;
        let empty_c = c_startup.join("empty-c.exe");
        check_exit_ok(&empty_c)?;
        let c_dir = c_startup.clone();
        let c_startup_note = format!(
            "Wall time of the already-built empty C program. Build command, not a sample: {}. For cl, /Od /MT selects the static CRT. One untimed functional spawn, one excluded warmup, then measured spawns. Standard I/O is null. The process still imports Windows system DLLs such as kernel32.",
            argv(&c.program, &c_args).join(" ")
        );
        workloads.push(run_workload(
            "process_startup_c",
            "serial",
            "c-static-crt",
            argv(&empty_c, &[]),
            &c_startup,
            &c_startup_note,
            warmup,
            runs,
            Capture::Status,
            move |_| {
                spec_command(&Spec {
                    program: empty_c.clone(),
                    args: Vec::new(),
                    cwd: c_dir.clone(),
                    env_replace: None,
                    extra_env: Vec::new(),
                })
            },
            || Ok(()),
        )?);
    }

    let dependents = dump_dependents(&work, c_compiler)?;
    let report = render_report(
        &date,
        official,
        runs,
        warmup,
        &rustc,
        rustc_proxy.as_deref(),
        &rustc_version,
        &go,
        go_version.trim(),
        &go_env_before,
        c_compiler,
        &c_search.notes,
        &workloads,
        &dependents,
    )?;
    if let Some(out) = &args.out {
        if let Some(parent) = out.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
            }
        }
        fs::write(out, &report).map_err(|e| format!("write {}: {e}", out.display()))?;
        log(&format!("wrote {}", out.display()));
    }
    println!("{report}");
    let _ = io::stdout().flush();
    Ok(())
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        self_test_only: false,
        probe: false,
        runs: 21,
        warmup: 1,
        date: None,
        out: None,
    };
    let mut it = env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--self-test" => args.self_test_only = true,
            "--probe" => args.probe = true,
            "--runs" => {
                let value = it.next().ok_or("--runs needs a number")?;
                args.runs = value.parse().map_err(|_| format!("bad --runs {value}"))?;
            }
            "--warmup" => {
                let value = it.next().ok_or("--warmup needs a number")?;
                args.warmup = value.parse().map_err(|_| format!("bad --warmup {value}"))?;
            }
            "--date" => args.date = Some(it.next().ok_or("--date needs a value")?),
            "--out" => args.out = Some(PathBuf::from(it.next().ok_or("--out needs a path")?)),
            "--help" | "-h" => {
                println!(
                    "phase0 [--self-test] [--probe] [--runs 21] [--warmup 1] [--date YYYY-MM-DD] [--out file.json]"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(args)
}

fn run_self_test() -> Result<(), String> {
    let median = median_ns(&[10, 1, 3, 2, 5, 4, 9, 8, 7, 6, 0])?;
    if median != 5 {
        return Err(format!("median of 0..=10 was {median}, expected 5"));
    }
    let series: Vec<u128> = (1..=11).collect();
    let variance = sample_variance_ns2(&series)?;
    if (variance - 11.0).abs() > 1e-9 {
        return Err(format!("variance of 1..=11 was {variance}, expected 11"));
    }
    let mean = mean_ns(&series);
    if (mean - 6.0).abs() > 1e-9 {
        return Err(format!("mean of 1..=11 was {mean}, expected 6"));
    }
    if median_ns(&[1, 2]).is_ok() {
        return Err("even sample count was accepted".into());
    }
    if sample_variance_ns2(&[1]).is_ok() {
        return Err("variance of one sample was accepted".into());
    }
    Ok(())
}

fn median_ns(samples: &[u128]) -> Result<u128, String> {
    if samples.is_empty() {
        return Err("median of an empty sample".into());
    }
    if samples.len() % 2 == 0 {
        return Err(format!(
            "sample count {} is even; the median would be an average, not an observed run",
            samples.len()
        ));
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    Ok(sorted[sorted.len() / 2])
}

fn mean_ns(samples: &[u128]) -> f64 {
    let sum: f64 = samples.iter().map(|sample| *sample as f64).sum();
    sum / samples.len() as f64
}

fn sample_variance_ns2(samples: &[u128]) -> Result<f64, String> {
    if samples.len() < 2 {
        return Err("sample variance needs at least two runs".into());
    }
    let mean = mean_ns(samples);
    let sum_sq: f64 = samples
        .iter()
        .map(|sample| {
            let delta = *sample as f64 - mean;
            delta * delta
        })
        .sum();
    Ok(sum_sq / (samples.len() - 1) as f64)
}

fn fixtures_dir() -> Result<PathBuf, String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../../fixtures"));
            candidates.push(dir.join("../../../fixtures"));
        }
    }
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join("harness/fixtures"));
        candidates.push(cwd.join("fixtures"));
    }
    for candidate in candidates {
        if candidate.join("hello.rs").is_file() {
            return fs::canonicalize(&candidate).map_err(|err| err.to_string());
        }
    }
    Err("could not find harness/fixtures".into())
}

fn prepare_work() -> Result<PathBuf, String> {
    let work = env::temp_dir().join("sting-phase0-harness");
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|err| format!("remove {}: {err}", work.display()))?;
    }
    fs::create_dir_all(&work).map_err(|err| err.to_string())?;
    Ok(work)
}

fn copy_fixture(src: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    fs::copy(src, dest).map_err(|err| format!("copy {} to {}: {err}", src.display(), dest.display()))?;
    Ok(())
}

fn write_gomod(dir: &Path, module: &str) -> Result<(), String> {
    fs::write(dir.join("go.mod"), format!("module {module}\n\ngo 1.27\n")).map_err(|err| err.to_string())
}

fn write_go(fixture: &Path, dest: &Path, nonce: usize) -> Result<(), String> {
    let src = fs::read_to_string(fixture).map_err(|err| format!("read {}: {err}", fixture.display()))?;
    fs::write(dest, format!("{}\n// nonce {}\n", src.trim_end(), nonce)).map_err(|err| err.to_string())
}

fn go_child_env() -> Vec<(String, String)> {
    vec![
        ("CGO_ENABLED".to_string(), "0".to_string()),
        ("GOTOOLCHAIN".to_string(), "local".to_string()),
    ]
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    let file = if name.to_ascii_lowercase().ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };
    for dir in env::split_paths(&path) {
        let candidate = dir.join(&file);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn find_vswhere() -> Option<PathBuf> {
    if let Some(found) = find_on_path("vswhere") {
        return Some(found);
    }
    for key in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = env::var_os(key) {
            let candidate = PathBuf::from(base).join(r"Microsoft Visual Studio\Installer\vswhere.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn resolve_rustc() -> Result<(PathBuf, Option<PathBuf>, String), String> {
    let proxy = find_on_path("rustc");
    let timed = if let Some(rustup) = find_on_path("rustup") {
        let (code, stdout, stderr) = run_capture(&rustup, &["which", "rustc"], None, None, &[])?;
        if code != 0 {
            return Err(format!("rustup which rustc failed: {}", tail(&stderr, 1000)));
        }
        PathBuf::from(stdout.trim())
    } else {
        proxy.clone().ok_or_else(|| "rustc.exe is not on PATH".to_string())?
    };
    if !timed.is_file() {
        return Err(format!("rustc path is not a file: {}", timed.display()));
    }
    let (code, stdout, stderr) = run_capture(&timed, &["-vV"], None, None, &[])?;
    if code != 0 {
        return Err(format!("rustc -vV failed: {}", tail(&stderr, 1000)));
    }
    Ok((timed, proxy, stdout))
}

fn snapshot_go_env(go: &Path) -> Result<Vec<(String, String)>, String> {
    let mut rows = Vec::new();
    for key in ["CGO_ENABLED", "GOCACHE", "GOFLAGS", "GOTOOLCHAIN", "GO111MODULE"] {
        let (code, stdout, stderr) = run_capture(go, &["env", key], None, None, &[])?;
        if code != 0 {
            return Err(format!("go env {key} failed: {}", tail(&stderr, 500)));
        }
        rows.push((key.to_string(), stdout.trim().to_string()));
    }
    Ok(rows)
}

fn discover_c(fixtures: &Path, work: &Path) -> Result<CSearch, String> {
    let mut notes = Vec::new();
    let mut candidates: Vec<CCompiler> = Vec::new();

    match find_on_path("cl") {
        Some(path) => {
            notes.push(format!("cl on PATH: {}", path.display()));
            candidates.push(CCompiler {
                kind: "cl".to_string(),
                program: path,
                version: String::new(),
                env_replace: None,
            });
        }
        None => notes.push("cl on PATH: not found".to_string()),
    }
    for (name, kind) in [("clang", "clang"), ("gcc", "gcc"), ("zig", "zig")] {
        match find_on_path(name) {
            Some(path) => {
                notes.push(format!("{name} on PATH: {}", path.display()));
                candidates.push(CCompiler {
                    kind: kind.to_string(),
                    program: path,
                    version: String::new(),
                    env_replace: None,
                });
            }
            None => notes.push(format!("{name} on PATH: not found")),
        }
    }
    match find_vswhere() {
        Some(vswhere) => {
            notes.push(format!("vswhere: {}", vswhere.display()));
            match cl_from_vswhere(&vswhere, work) {
                Ok(found) => {
                    notes.push(format!("cl via vswhere: {}", found.program.display()));
                    candidates.push(found);
                }
                Err(err) => notes.push(format!("cl via vswhere: {err}")),
            }
        }
        None => notes.push("vswhere: not found".to_string()),
    }

    let probe_dir = work.join("c-probe");
    fs::create_dir_all(&probe_dir).map_err(|err| err.to_string())?;
    copy_fixture(&fixtures.join("hello.c"), &probe_dir.join("hello.c"))?;
    for mut candidate in candidates {
        let args = c_args(&candidate.kind, "hello.c", "probe-c.exe", "probe-c.obj", "probe-c.pdb");
        match build_once(
            &candidate.program,
            &args,
            &probe_dir,
            candidate.env_replace.as_deref(),
            &[],
            "c probe",
        ) {
            Ok(()) => {
                candidate.version = compiler_version(&candidate)?;
                let _ = fs::remove_file(probe_dir.join("probe-c.exe"));
                return Ok(CSearch {
                    compiler: Some(candidate),
                    notes,
                });
            }
            Err(err) => notes.push(format!("{} probe failed: {}", candidate.program.display(), err)),
        }
    }
    for note in &notes {
        log(note);
    }
    Ok(CSearch {
        compiler: None,
        notes,
    })
}

fn cl_from_vswhere(vswhere: &Path, work: &Path) -> Result<CCompiler, String> {
    let (code, path_out, path_err) = run_capture(
        vswhere,
        &[
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-find",
            r"VC\Tools\MSVC\**\bin\Hostx64\x64\cl.exe",
        ],
        None,
        None,
        &[],
    )?;
    if code != 0 {
        return Err(format!("vswhere -find failed: {}", tail(&path_err, 500)));
    }
    let mut cls: Vec<PathBuf> = path_out
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .collect();
    cls.sort();
    let cl = cls.pop().ok_or_else(|| "vswhere found no Hostx64 cl.exe".to_string())?;
    let (root_code, root_out, root_err) = run_capture(
        vswhere,
        &[
            "-latest",
            "-products",
            "*",
            "-requires",
            "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
            "-property",
            "installationPath",
        ],
        None,
        None,
        &[],
    )?;
    if root_code != 0 {
        return Err(format!("vswhere installationPath failed: {}", tail(&root_err, 500)));
    }
    let root = PathBuf::from(root_out.trim());
    let vcvars = root.join(r"VC\Auxiliary\Build\vcvars64.bat");
    if !vcvars.is_file() {
        return Err(format!("vcvars64.bat is missing at {}", vcvars.display()));
    }
    let env_replace = load_vcvars(&vcvars, work)?;
    Ok(CCompiler {
        kind: "cl".to_string(),
        program: cl,
        version: String::new(),
        env_replace: Some(env_replace),
    })
}

fn load_vcvars(vcvars: &Path, work: &Path) -> Result<Vec<(OsString, OsString)>, String> {
    // A helper .bat avoids cmd.exe's quote-stripping of a /c argument that
    // itself contains quotes. The helper is setup, not a timed sample.
    let helper = work.join("vcvars-capture.bat");
    let body = format!("@echo off\r\ncall \"{}\" >nul\r\nif errorlevel 1 exit /b 1\r\nset\r\n", vcvars.display());
    fs::write(&helper, body).map_err(|err| format!("write {}: {err}", helper.display()))?;
    let mut cmd = Command::new("cmd.exe");
    cmd.arg("/d").arg("/c").arg(&helper);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = cmd
        .output()
        .map_err(|err| format!("run cmd.exe for vcvars: {err}"))?;
    if !output.status.success() {
        return Err(format!(
            "vcvars64.bat failed: {}",
            tail(&String::from_utf8_lossy(&output.stderr), 1500)
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut env = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.is_empty() {
            continue;
        }
        env.push((OsString::from(key), OsString::from(value)));
    }
    for required in ["INCLUDE", "LIB", "Path"] {
        let present = env.iter().any(|(key, _)| key.eq_ignore_ascii_case(required));
        if !present {
            return Err(format!("vcvars environment has no {required}"));
        }
    }
    Ok(env)
}

fn compiler_version(compiler: &CCompiler) -> Result<String, String> {
    let (args, allow_failure): (&[&str], bool) = match compiler.kind.as_str() {
        "cl" => (&[][..], true),
        "clang" | "gcc" => (&["--version"], false),
        "zig" => (&["version"], false),
        other => return Err(format!("unknown c compiler kind {other}")),
    };
    let (code, stdout, stderr) = run_capture(
        &compiler.program,
        args,
        compiler.env_replace.as_deref(),
        None,
        &[],
    )?;
    if !allow_failure && code != 0 {
        return Err(format!(
            "{} version exited {code}: {}",
            compiler.program.display(),
            tail(&stderr, 1000)
        ));
    }
    let text = if !stderr.trim().is_empty() { stderr } else { stdout };
    Ok(text.lines().find(|line| !line.trim().is_empty()).unwrap_or("unknown").trim().to_string())
}

fn c_args(kind: &str, source: &str, exe: &str, obj: &str, pdb: &str) -> Vec<String> {
    match kind {
        "cl" => vec![
            "/nologo".to_string(),
            "/Od".to_string(),
            "/MT".to_string(),
            "/TC".to_string(),
            format!("/Fd:{pdb}"),
            format!("/Fo:{obj}"),
            format!("/Fe:{exe}"),
            source.to_string(),
        ],
        "clang" | "gcc" => vec!["-O0".to_string(), "-o".to_string(), exe.to_string(), source.to_string()],
        "zig" => vec![
            "cc".to_string(),
            "-O0".to_string(),
            "-o".to_string(),
            exe.to_string(),
            source.to_string(),
        ],
        other => panic!("unknown c compiler kind {other}"),
    }
}

fn assert_go_recompiles(go: &Path, fixture: &Path, dir: &Path) -> Result<(), String> {
    write_go(fixture, &dir.join("hello.go"), 900_001)?;
    let (code, stdout, stderr) = run_capture(
        go,
        &["build", "-n", "-o", "hello-go.exe", "."],
        None,
        Some(dir),
        &[("CGO_ENABLED", "0"), ("GOTOOLCHAIN", "local")],
    )?;
    if code != 0 {
        return Err(format!("go build -n failed: {}", tail(&stderr, 1500)));
    }
    let combined = format!("{stdout}\n{stderr}");
    if !combined.contains("compile.exe") && !combined.contains("compile ") {
        return Err(format!(
            "go build -n did not plan to compile the main package; cache bust failed: {}",
            tail(&combined, 1500)
        ));
    }
    Ok(())
}

fn build_once(
    program: &Path,
    args: &[String],
    cwd: &Path,
    env_replace: Option<&[(OsString, OsString)]>,
    extra_env: &[(&str, &str)],
    label: &str,
) -> Result<(), String> {
    let extra: Vec<(String, String)> = extra_env
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect();
    let mut cmd = spec_command(&Spec {
        program: program.to_path_buf(),
        args: args.to_vec(),
        cwd: cwd.to_path_buf(),
        env_replace: env_replace.map(|pairs| pairs.to_vec()),
        extra_env: extra,
    })?;
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = cmd
        .output()
        .map_err(|err| format!("{label}: run {}: {err}", program.display()))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "{label} failed ({:?}): {} {}",
            output.status.code(),
            tail(&err, 1500),
            tail(&out, 500)
        ));
    }
    Ok(())
}

fn run_workload<F, A>(
    name: &str,
    class: &str,
    baseline: &str,
    command: Vec<String>,
    cwd: &Path,
    notes: &str,
    warmup: usize,
    runs: usize,
    capture: Capture,
    mut prepare: F,
    mut after_warmup: A,
) -> Result<Workload, String>
where
    F: FnMut(usize) -> Result<Command, String>,
    A: FnMut() -> Result<(), String>,
{
    let mut warmup_ns = Vec::new();
    for index in 0..warmup {
        let (ns, code, err) = time_command(prepare(index)?, &capture)?;
        if code != 0 {
            return Err(format!(
                "{name} warmup {} exited {code}: {}",
                index + 1,
                tail(&err, 2000)
            ));
        }
        log(&format!("{name} warmup {} {}", index + 1, fmt_ns(ns)));
        warmup_ns.push(ns);
    }
    after_warmup()?;
    let mut samples_ns = Vec::new();
    for index in 0..runs {
        let (ns, code, err) = time_command(prepare(warmup + index)?, &capture)?;
        if code != 0 {
            return Err(format!(
                "{name} sample {} exited {code}: {}",
                index + 1,
                tail(&err, 2000)
            ));
        }
        log(&format!("{name} {}/{} {}", index + 1, runs, fmt_ns(ns)));
        samples_ns.push(ns);
    }
    let median = median_ns(&samples_ns)?;
    log(&format!("{name} median {}", fmt_ns(median)));
    Ok(Workload {
        name: name.to_string(),
        class: class.to_string(),
        baseline: baseline.to_string(),
        command,
        cwd: cwd.display().to_string(),
        notes: notes.to_string(),
        warmup_ns,
        samples_ns,
    })
}

fn time_command(mut cmd: Command, capture: &Capture) -> Result<(u128, i32, String), String> {
    assert_exe(Path::new(cmd.get_program()))?;
    match capture {
        Capture::Output => {
            cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let start = Instant::now();
            let output = cmd.output().map_err(|err| format!("spawn: {err}"))?;
            let ns = start.elapsed().as_nanos();
            let code = output.status.code().unwrap_or(-1);
            let err = String::from_utf8_lossy(&output.stderr).into_owned();
            Ok((ns, code, err))
        }
        Capture::Status => {
            cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            let start = Instant::now();
            let status = cmd.status().map_err(|err| format!("spawn: {err}"))?;
            let ns = start.elapsed().as_nanos();
            Ok((ns, status.code().unwrap_or(-1), String::new()))
        }
    }
}

fn spec_command(spec: &Spec) -> Result<Command, String> {
    assert_exe(&spec.program)?;
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args).current_dir(&spec.cwd);
    if let Some(env) = &spec.env_replace {
        cmd.env_clear();
        for (key, value) in env {
            cmd.env(key, value);
        }
    }
    for (key, value) in &spec.extra_env {
        cmd.env(key, value);
    }
    Ok(cmd)
}

fn assert_exe(path: &Path) -> Result<(), String> {
    let ext = path.extension().and_then(OsStr::to_str).unwrap_or("");
    if !ext.eq_ignore_ascii_case("exe") {
        return Err(format!(
            "refusing to time a non-exe program: {}",
            path.display()
        ));
    }
    Ok(())
}

fn check_prints_hello(exe: &Path) -> Result<(), String> {
    let output = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|err| format!("run {}: {err}", exe.display()))?;
    if !output.status.success() {
        return Err(format!(
            "{} exited {:?}: {}",
            exe.display(),
            output.status.code(),
            tail(&String::from_utf8_lossy(&output.stderr), 500)
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let trimmed = text.trim_end_matches(['\r', '\n']);
    if trimmed != "hello" {
        return Err(format!("{} printed {text:?}", exe.display()));
    }
    Ok(())
}

fn check_exit_ok(exe: &Path) -> Result<(), String> {
    let status = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|err| format!("run {}: {err}", exe.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} exited {:?}", exe.display(), status.code()))
    }
}

fn run_capture(
    program: &Path,
    args: &[&str],
    env_replace: Option<&[(OsString, OsString)]>,
    cwd: Option<&Path>,
    extra_env: &[(&str, &str)],
) -> Result<(i32, String, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    if let Some(env) = env_replace {
        cmd.env_clear();
        for (key, value) in env {
            cmd.env(key, value);
        }
    }
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    let output = cmd
        .output()
        .map_err(|err| format!("run {}: {err}", program.display()))?;
    Ok((
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

fn dump_dependents(work: &Path, c: Option<&CCompiler>) -> Result<Vec<(String, String)>, String> {
    let Some(c) = c else {
        return Ok(vec![(
            "dumpbin".to_string(),
            "not run; no C toolchain environment was available".to_string(),
        )]);
    };
    if c.kind != "cl" {
        return Ok(vec![(
            "dumpbin".to_string(),
            "not run; selected C compiler is not cl".to_string(),
        )]);
    }
    let dumpbin = c.program.parent().unwrap().join("dumpbin.exe");
    if !dumpbin.is_file() {
        return Ok(vec![(
            "dumpbin".to_string(),
            format!("not found next to {}", c.program.display()),
        )]);
    }
    let mut rows = Vec::new();
    for (label, rel) in [
        ("empty-rs.exe", "rust-startup/empty-rs.exe"),
        ("empty-go.exe", "go-startup/empty-go.exe"),
        ("empty-c.exe", "c-startup/empty-c.exe"),
    ] {
        let exe = work.join(rel);
        if !exe.is_file() {
            rows.push((label.to_string(), format!("missing {}", exe.display())));
            continue;
        }
        let (code, stdout, stderr) = run_capture(
            &dumpbin,
            &["/nologo", "/dependents", &exe.display().to_string()],
            c.env_replace.as_deref(),
            None,
            &[],
        )?;
        let body = if code == 0 {
            stdout
        } else {
            format!("dumpbin exited {code}\n{stderr}\n{stdout}")
        };
        rows.push((label.to_string(), body));
    }
    Ok(rows)
}

fn render_report(
    date: &str,
    official: bool,
    runs: usize,
    warmup: usize,
    rustc: &Path,
    rustc_proxy: Option<&Path>,
    rustc_version: &str,
    go: &Path,
    go_version: &str,
    go_env_before: &[(String, String)],
    c: Option<&CCompiler>,
    c_notes: &[String],
    workloads: &[Workload],
    dependents: &[(String, String)],
) -> Result<String, String> {
    let mut out = String::new();
    out.push_str("{\n");
    push_kv(&mut out, "date", &json_string(date), false);
    push_kv(&mut out, "official", if official { "true" } else { "false" }, false);
    push_kv(&mut out, "shell_in_timed_path", "false", false);
    push_kv(
        &mut out,
        "timer",
        &json_string("std::time::Instant"),
        false,
    );
    push_kv(
        &mut out,
        "timer_note",
        &json_string(
            "On rustc 1.98.1 Windows, Instant::now reads QueryPerformanceCounter through the standard library. This binary does not call the counter itself and does not copy that source.",
        ),
        false,
    );
    push_kv(&mut out, "runs", &runs.to_string(), false);
    push_kv(&mut out, "warmup_excluded", &warmup.to_string(), false);
    push_kv(
        &mut out,
        "median_definition",
        &json_string("middle value of the sorted sample; the run count is odd, so the median is an observed sample"),
        false,
    );
    push_kv(
        &mut out,
        "variance_definition",
        &json_string("sample variance with Bessel correction, sum((x-mean)^2)/(n-1), unit nanoseconds squared"),
        false,
    );
    out.push_str("  \"host\": {\n");
    out.push_str(&format!("    \"os\": {},\n", json_string(env::consts::OS)));
    out.push_str(&format!("    \"arch\": {}\n", json_string(env::consts::ARCH)));
    out.push_str("  },\n");
    out.push_str("  \"toolchains\": {\n");
    out.push_str("    \"rustc\": {\n");
    out.push_str(&format!("      \"timed_path\": {},\n", json_string(&rustc.display().to_string())));
    out.push_str(&format!(
        "      \"path_proxy\": {},\n",
        match rustc_proxy {
            Some(path) => json_string(&path.display().to_string()),
            None => "null".to_string(),
        }
    ));
    out.push_str(&format!("      \"version_text\": {}\n", json_string(rustc_version.trim_end())));
    out.push_str("    },\n");
    out.push_str("    \"go\": {\n");
    out.push_str(&format!("      \"path\": {},\n", json_string(&go.display().to_string())));
    out.push_str(&format!("      \"version\": {},\n", json_string(go_version)));
    out.push_str("      \"env_before_explicit_flags\": {\n");
    for (i, (key, value)) in go_env_before.iter().enumerate() {
        let comma = if i + 1 == go_env_before.len() { "" } else { "," };
        out.push_str(&format!("        {}: {}{comma}\n", json_string(key), json_string(value)));
    }
    out.push_str("      },\n");
    out.push_str("      \"explicit_child_env\": {\"CGO_ENABLED\": \"0\", \"GOTOOLCHAIN\": \"local\"}\n");
    out.push_str("    },\n");
    out.push_str("    \"c\": ");
    if let Some(c) = c {
        out.push_str("{\n");
        out.push_str(&format!("      \"status\": \"measured\",\n"));
        out.push_str(&format!("      \"kind\": {},\n", json_string(&c.kind)));
        out.push_str(&format!("      \"path\": {},\n", json_string(&c.program.display().to_string())));
        out.push_str(&format!("      \"version\": {},\n", json_string(&c.version)));
        out.push_str(&format!(
            "      \"environment\": {},\n",
            json_string(if c.env_replace.is_some() {
                "replaced with the environment printed by vcvars64.bat; capture used cmd.exe and is not a sample"
            } else {
                "inherited"
            })
        ));
        out.push_str("      \"lookups\": [\n");
        for (i, note) in c_notes.iter().enumerate() {
            let comma = if i + 1 == c_notes.len() { "" } else { "," };
            out.push_str(&format!("        {}{comma}\n", json_string(note)));
        }
        out.push_str("      ]\n");
        out.push_str("    }\n");
    } else {
        out.push_str("{\n");
        out.push_str("      \"status\": \"unavailable\",\n");
        out.push_str("      \"lookups\": [\n");
        for (i, note) in c_notes.iter().enumerate() {
            let comma = if i + 1 == c_notes.len() { "" } else { "," };
            out.push_str(&format!("        {}{comma}\n", json_string(note)));
        }
        out.push_str("      ]\n");
        out.push_str("    }\n");
    }
    out.push_str("  },\n");
    out.push_str("  \"workloads\": [\n");
    for (i, workload) in workloads.iter().enumerate() {
        let comma = if i + 1 == workloads.len() { "" } else { "," };
        out.push_str(&render_workload(workload)?);
        out.push_str(comma);
        out.push('\n');
    }
    out.push_str("  ],\n");
    out.push_str("  \"startup_binary_dependents\": [\n");
    for (i, (name, body)) in dependents.iter().enumerate() {
        let comma = if i + 1 == dependents.len() { "" } else { "," };
        out.push_str("    {\n");
        out.push_str(&format!("      \"name\": {},\n", json_string(name)));
        out.push_str(&format!("      \"dumpbin\": {}\n", json_string(body.trim_end())));
        out.push_str(&format!("    }}{comma}\n"));
    }
    out.push_str("  ]\n");
    out.push_str("}\n");
    Ok(out)
}

fn render_workload(workload: &Workload) -> Result<String, String> {
    let median = median_ns(&workload.samples_ns)?;
    let min = workload.samples_ns.iter().copied().min().unwrap();
    let max = workload.samples_ns.iter().copied().max().unwrap();
    let (mean, variance, stddev) = if workload.samples_ns.len() >= 2 {
        let mean = mean_ns(&workload.samples_ns);
        let variance = sample_variance_ns2(&workload.samples_ns)?;
        (
            json_f64(mean)?,
            json_f64(variance)?,
            json_f64(variance.sqrt())?,
        )
    } else {
        ("null".to_string(), "null".to_string(), "null".to_string())
    };
    let mut out = String::new();
    out.push_str("    {\n");
    out.push_str(&format!("      \"name\": {},\n", json_string(&workload.name)));
    out.push_str(&format!("      \"class\": {},\n", json_string(&workload.class)));
    out.push_str(&format!("      \"baseline\": {},\n", json_string(&workload.baseline)));
    out.push_str(&format!("      \"command\": {},\n", json_string_array(&workload.command)));
    out.push_str(&format!("      \"cwd\": {},\n", json_string(&workload.cwd)));
    out.push_str(&format!("      \"notes\": {},\n", json_string(&workload.notes)));
    out.push_str(&format!("      \"n\": {},\n", workload.samples_ns.len()));
    out.push_str(&format!("      \"warmup_ns\": {},\n", json_u128_array(&workload.warmup_ns)));
    out.push_str(&format!("      \"median_ns\": {median},\n"));
    out.push_str(&format!("      \"mean_ns\": {mean},\n"));
    out.push_str(&format!("      \"sample_variance_ns2\": {variance},\n"));
    out.push_str(&format!("      \"sample_stddev_ns\": {stddev},\n"));
    out.push_str(&format!("      \"min_ns\": {min},\n"));
    out.push_str(&format!("      \"max_ns\": {max},\n"));
    out.push_str(&format!("      \"samples_ns\": {}\n", json_u128_array(&workload.samples_ns)));
    out.push_str("    }");
    Ok(out)
}

fn push_kv(out: &mut String, key: &str, value: &str, last: bool) {
    let comma = if last { "" } else { "," };
    out.push_str(&format!("  \"{key}\": {value}{comma}\n"));
}

fn json_string(value: &str) -> String {
    format!("\"{}\"", json_escape(value))
}

fn json_escape(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out
}

fn json_string_array(items: &[String]) -> String {
    let parts: Vec<String> = items.iter().map(|item| json_string(item)).collect();
    format!("[{}]", parts.join(", "))
}

fn json_u128_array(items: &[u128]) -> String {
    let parts: Vec<String> = items.iter().map(|item| item.to_string()).collect();
    format!("[{}]", parts.join(", "))
}

fn json_f64(value: f64) -> Result<String, String> {
    if !value.is_finite() {
        return Err(format!("non-finite statistic {value}"));
    }
    Ok(format!("{value}"))
}

fn argv(program: &Path, args: &[String]) -> Vec<String> {
    let mut out = vec![program.display().to_string()];
    out.extend(args.iter().cloned());
    out
}

fn fmt_ns(ns: u128) -> String {
    format!("{ns} ns ({:.3} ms)", ns as f64 / 1_000_000.0)
}

fn tail(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let skip = trimmed.chars().count() - max_chars;
    trimmed.chars().skip(skip).collect()
}

fn log(message: &str) {
    eprintln!("{message}");
    let _ = io::stderr().flush();
}

#[cfg(test)]
mod tests {
    use super::run_self_test;

    #[test]
    fn statistics_match_closed_form() {
        run_self_test().unwrap();
    }
}
