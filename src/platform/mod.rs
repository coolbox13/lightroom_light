use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Returns `true` if `path` lives on a non-local filesystem (e.g. SMB/AFP/NFS network share).
/// Uses macOS `statfs` (`MNT_LOCAL` flag), compatible with macOS 10.15 Catalina and Apple Silicon.
pub fn is_network_volume(path: &Path) -> bool {
    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statfs(c_path.as_ptr(), &mut stat) };
    if rc != 0 {
        return false;
    }
    (stat.f_flags & (libc::MNT_LOCAL as u32)) == 0
}

/// Catalina-safe native macOS file picker (avoids macOS 11+ `UniformTypeIdentifiers.framework`).
pub fn pick_lrcat_file() -> Option<PathBuf> {
    let script = r#"POSIX path of (choose file with prompt "Select a Lightroom Classic catalog (.lrcat)" of type {"lrcat"})"#;
    run_osascript_path(script)
}

/// Catalina-safe native macOS folder picker (used for Export destination & root volume remapping).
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

/// Reveals a file or folder in macOS Finder (`open -R`).
pub fn reveal_in_finder(path: &Path) {
    let _ = Command::new("/usr/bin/open").arg("-R").arg(path).spawn();
}

/// Opens macOS QuickLook preview window (`qlmanage -p`) for a file on disk.
pub fn quicklook_file(path: &Path) {
    let _ = Command::new("/usr/bin/qlmanage")
        .arg("-p")
        .arg(path)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}
