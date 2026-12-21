use std::env;
use std::path::PathBuf;
use std::process;

fn usage() -> String {
    "sting — compile a .sting file to a native Windows executable\n\n\
     Usage:\n\
       sting <input.sting> [-o <output.exe>]\n\
     \n\
     The compiler lexes, parses, type-checks, emits C, and invokes cl.exe.\n"
        .to_string()
}

fn main() {
    let mut args = env::args().skip(1);
    let mut input: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return;
            }
            "-o" => {
                let path = args.next().unwrap_or_else(|| {
                    eprintln!("error: `-o` requires an output path");
                    process::exit(1);
                });
                output = Some(PathBuf::from(path));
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

    let output = output.unwrap_or_else(|| sting::default_output_path(&input));

    match sting::compile_file(&input, &output) {
        Ok(()) => {}
        Err(err) => {
            err.emit();
            if output.exists() {
                let _ = std::fs::remove_file(&output);
            }
            process::exit(1);
        }
    }
}
