use std::path::PathBuf;

/// Resolve a standard module independently of the caller's working directory.
pub(crate) fn standard_dir(name: &str) -> Result<PathBuf, String> {
    let root = match std::env::var_os("STING_STD_PATH") {
        Some(path) if !path.is_empty() => PathBuf::from(path),
        _ => {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let bin = exe.parent().ok_or("cannot locate compiler directory")?;
            let adjacent = bin.join("stdlib");
            if adjacent.is_dir() { adjacent } else { bin.join("../stdlib") }
        }
    };
    let path = root.join(format!("{name}.sting"));
    if !path.is_file() {
        return Err(format!("cannot load std::{name} at {}. Set STING_STD_PATH to the stdlib directory", path.display()));
    }
    Ok(root)
}
