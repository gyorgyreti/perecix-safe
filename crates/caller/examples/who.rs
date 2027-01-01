//! For trials: `who serve <channel>` prints who has called, line by line, as the system tells it; `who call <channel>` calls.
use std::io::{Read, Write};

#[cfg(windows)]
fn main() {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe};
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "call" {
        // SECURITY_IDENTIFICATION: the other end may see who we are, not act as us.
        let mut f = std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(0x1_0000).open(&a[2]).unwrap();
        f.write_all(b"x").unwrap();
        let _ = f.read(&mut [0]);
        return;
    }
    let name: Vec<u16> = a[2].encode_utf16().chain([0]).collect();
    let h = unsafe { CreateNamedPipeW(name.as_ptr(), 3, 0, 1, 512, 512, 0, std::ptr::null()) };
    let mut f = std::mem::ManuallyDrop::new(unsafe { <std::fs::File as std::os::windows::io::FromRawHandle>::from_raw_handle(h as _) });
    loop {
        unsafe { ConnectNamedPipe(h, std::ptr::null_mut()) };
        f.read_exact(&mut [0]).unwrap();
        println!("{}", told(caller::of(f.as_raw_handle())));
        unsafe { DisconnectNamedPipe(h) };
    }
}

#[cfg(unix)]
fn main() {
    use std::os::fd::AsRawFd;
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "call" {
        let mut s = std::os::unix::net::UnixStream::connect(&a[2]).unwrap();
        s.write_all(b"x").unwrap();
        let _ = s.read(&mut [0]);
        return;
    }
    for s in std::os::unix::net::UnixListener::bind(&a[2]).unwrap().incoming() {
        let mut s = s.unwrap();
        s.read_exact(&mut [0]).unwrap();
        println!("{}", told(caller::of(s.as_raw_fd())));
    }
}

fn told(r: Result<vault_core::access::Caller, String>) -> String {
    let _ = std::io::stdout().flush();
    r.map_or_else(|e| format!("error: {e}"), |c| serde_json::to_string(&c).unwrap())
}
