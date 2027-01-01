//! Which program is at the other end of a local channel. Nothing here comes from what the program says of itself: the
//! operating system tells whose file is running, who may change it, and who has signed it.
//!
//! What it can't tell: whether another program acts through it. An ordinary program of the user can be made to do anything by
//! any other one, so such a program is `Level::Weak`, and the user is asked at every reading.

use vault_core::access::{Caller, Level};

#[cfg(windows)]
#[path = "windows.rs"]
mod system;
#[cfg(target_os = "macos")]
#[path = "macos.rs"]
mod system;

/// The handle of the pipe's end here, or the number of the socket.
#[cfg(windows)]
pub type Channel = std::os::windows::io::RawHandle;
#[cfg(unix)]
pub type Channel = std::os::fd::RawFd;

/// Programs that run whatever they are given: connecting one would connect every script and command on the computer.
const RUN_ANYTHING: [&str; 32] = [
    "python", "pythonw", "py", "pyw", "node", "deno", "bun", "ruby", "perl", "php", "java", "javaw", "dotnet", "cmd", "powershell", "pwsh", "powershell_ise", "wscript", "cscript", "mshta", "rundll32", "bash", "sh",
    "zsh", "fish", "dash", "osascript", "wsl", "ssh", "nc", "socat", "curl",
];

pub fn runs_anything(path: &str) -> bool {
    let file = path.rsplit(['/', '\\']).next().unwrap_or_default().to_lowercase();
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    // `python3.13` too
    let stem = stem.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-');
    RUN_ANYTHING.contains(&stem)
}

/// The name shown for it: of the app it is in on a Mac, otherwise of its file.
fn name_of(path: &str) -> String {
    if let Some(app) = path.split('/').find_map(|p| p.strip_suffix(".app")) {
        return app.into();
    }
    let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
    file.strip_suffix(".exe").unwrap_or(file).into()
}

fn weak(path: String) -> Caller {
    let key = if cfg!(windows) { path.to_lowercase() } else { path.clone() };
    Caller { key: format!("path:{key}"), name: name_of(&path), path, level: Level::Weak, scripts: false }
}

/// On Windows only after something has been read from the channel.
#[cfg(any(windows, target_os = "macos"))]
pub fn of(channel: Channel) -> Result<Caller, String> {
    system::of(channel)
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn of(_: Channel) -> Result<Caller, String> {
    Err("not on this system".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_runs_anything_is_known() {
        for p in [r"C:\Python\python.exe", "/usr/bin/python3.13", "/bin/zsh", r"C:\Windows\System32\cmd.EXE", "/opt/node-22/bin/node"] {
            assert!(runs_anything(p), "{p}");
        }
        for p in [r"C:\Program Files\Perecix Scripts\perecix-scripts.exe", "/Applications/Shell Notes.app/Contents/MacOS/notes", ""] {
            assert!(!runs_anything(p), "{p}");
        }
    }

    #[test]
    fn names() {
        assert_eq!(name_of("/Applications/Some App.app/Contents/MacOS/some"), "Some App");
        assert_eq!(name_of(r"C:\Program Files\A\some app.exe"), "some app");
    }
}
