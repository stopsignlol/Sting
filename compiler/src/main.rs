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
       sting [--error-format=human|json] <input.sting> [-o <output.exe>]\n\
       sting fmt <input.sting>\n\
     \n\
     Default diagnostics are human (`error:` plus file:line:col).\n\
     `--error-format=json` prints one JSON object per diagnostic on stderr.\n\
     `sting fmt` rewrites the file to canonical form (parse only; comments dropped).\n\
     Incremental compile reuses the exe when source bytes and compiler version match.\n"
        .to_string()
}

fn emit_err(err: &sting::diag::CompileError, format: &ErrorFormat) {
    match format {
        ErrorFormat::Human => err.emit(),
        ErrorFormat::Json => err.emit_json(),
    }
}

fn main() {
    let mut args = env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut error_format = ErrorFormat::Human;
    let mut fmt = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return;
            }
            "fmt" if input.is_none() && !fmt => {
                fmt = true;
            }
            "-o" => {
                let path = args.next().unwrap_or_else(|| {
                    eprintln!("error: `-o` requires an output path");
                    process::exit(1);
                });
                output = Some(PathBuf::from(path));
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

    if fmt {
        match sting::fmt::format_file(&input) {
            Ok(_) => {}
            Err(err) => {
                emit_err(&err, &error_format);
                process::exit(1);
            }
        }
        return;
    }

    let output = output.unwrap_or_else(|| sting::default_output_path(&input));

    match sting::compile_file(&input, &output) {
        Ok(sting::CompileStatus::Built) => {}
        Ok(sting::CompileStatus::Reused) => {
            eprintln!("note: incremental: reused {}", output.display());
        }
        Err(err) => {
            emit_err(&err, &error_format);
            if output.exists() {
                let _ = std::fs::remove_file(&output);
            }
            process::exit(1);
        }
    }
}
