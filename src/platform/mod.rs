use std::path::PathBuf;
use std::process::Command;

/// Catalina-safe native macOS file picker (avoids macOS 11+ `UniformTypeIdentifiers.framework`).
pub fn pick_lrcat_file() -> Option<PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Select a Lightroom Classic catalog (.lrcat)" of type {"lrcat"})"#;
    run_osascript_path(script)
}

/// Catalina-safe native macOS folder picker (used for Export destination & root volume remapping).
#[allow(dead_code)]
pub fn pick_folder(prompt: &str) -> Option<PathBuf> {
    let escaped = prompt.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(r#"POSIX path of (choose folder with prompt "{escaped}")"#);
    run_osascript_path(&script)
}

fn run_osascript_path(script: &str) -> Option<PathBuf> {
    let output = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let path_str = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if path_str.is_empty() {
        None
    } else {
        Some(PathBuf::from(path_str))
    }
}
