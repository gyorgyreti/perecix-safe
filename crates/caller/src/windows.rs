use std::ffi::c_void;

use vault_core::access::{Caller, Level};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE};
use windows_sys::Win32::Security::{GetTokenInformation, RevertToSelf, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Pipes::{GetNamedPipeClientProcessId, ImpersonateNamedPipeClient};
use windows_sys::Win32::System::Threading::{GetCurrentThread, OpenProcess, OpenProcessToken, OpenThreadToken, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath};

const SCRIPTS: &str = r"Perecix Scripts\perecix-scripts.exe";

struct Open(HANDLE);
impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn problem(what: &str) -> String {
    format!("{what}: {}", unsafe { GetLastError() })
}

fn elevated(token: &Open) -> Result<bool, String> {
    let (mut e, mut n) = (TOKEN_ELEVATION { TokenIsElevated: 0 }, 0);
    let ok = unsafe { GetTokenInformation(token.0, TokenElevation, (&raw mut e).cast(), size_of::<TOKEN_ELEVATION>() as u32, &mut n) };
    if ok == 0 { Err(problem("rights")) } else { Ok(e.TokenIsElevated != 0) }
}

/// Whether the one that opened the pipe did it as administrator. The number of a process could belong to another one by now;
/// this belongs to the connection itself.
fn opened_elevated(pipe: HANDLE) -> Result<bool, String> {
    unsafe {
        if ImpersonateNamedPipeClient(pipe) == 0 {
            return Err(problem("the other end"));
        }
        let mut t: HANDLE = std::ptr::null_mut();
        let ok = OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut t);
        let r = if ok == 0 { Err(problem("the rights of the other end")) } else { Ok(Open(t)) };
        // Going on with the rights of the other would be worse than ending.
        if RevertToSelf() == 0 {
            std::process::abort();
        }
        elevated(&r?)
    }
}

/// Not from the environment, which other programs can set.
fn folder(id: &GUID) -> Option<String> {
    unsafe {
        let mut p = std::ptr::null_mut();
        let r = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p);
        let s = (r == 0 && !p.is_null()).then(|| {
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
        });
        CoTaskMemFree(p as *const c_void);
        s
    }
}

/// The part after the folder, if the path is in it.
fn inside<'a>(path: &'a str, folder: &str) -> Option<&'a str> {
    let head = path.get(..folder.len())?;
    if head.to_lowercase() == folder.to_lowercase() { path[folder.len()..].strip_prefix('\\') } else { None }
}

pub fn of(pipe: super::Channel) -> Result<Caller, String> {
    let pipe = pipe as HANDLE;
    let mut pid = 0;
    if unsafe { GetNamedPipeClientProcessId(pipe, &mut pid) } == 0 {
        return Err(problem("whose it is"));
    }
    // While it is open here, no other process can get its number.
    let p = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if p.is_null() {
        return Err(problem("the program"));
    }
    let p = Open(p);
    let (mut name, mut n) = (vec![0u16; 32_768], 32_768u32);
    if unsafe { QueryFullProcessImageNameW(p.0, 0, name.as_mut_ptr(), &mut n) } == 0 {
        return Err(problem("its file"));
    }
    let path = String::from_utf16_lossy(&name[..n as usize]);
    let mut t: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(p.0, TOKEN_QUERY, &mut t) } == 0 {
        return Err(problem("its rights"));
    }
    let admin = elevated(&Open(t))? && opened_elevated(pipe)?;
    let mut c = super::weak(path);
    let programs = folder(&FOLDERID_ProgramFiles);
    if admin && [&programs, &folder(&FOLDERID_ProgramFilesX86)].into_iter().flatten().any(|f| inside(&c.path, f).is_some()) {
        c.level = Level::Admin;
        c.scripts = programs.as_deref().and_then(|f| inside(&c.path, f)).is_some_and(|r| r.eq_ignore_ascii_case(SCRIPTS));
        if c.scripts {
            c.name = "Perecix Scripts".into();
        }
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_really_in_the_folder() {
        let f = r"C:\Program Files";
        assert_eq!(inside(r"c:\program files\A\b.exe", f), Some(r"A\b.exe"));
        for p in [r"C:\Program Files Fake\A\b.exe", r"C:\Program Files", r"D:\Program Files\A\b.exe", r"C:\Prógram Files\x"] {
            assert_eq!(inside(p, f), None, "{p}");
        }
        assert!(folder(&FOLDERID_ProgramFiles).is_some());
    }
}
