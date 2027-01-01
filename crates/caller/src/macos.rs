use std::ffi::{c_char, c_void};

use core_foundation::base::{CFType, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::data::CFData;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use vault_core::access::{Caller, Level};

/// The Perecix apps on a Mac are signed with a certificate of our own (`.github/mac-certificate.sha1` in perecix-scripts).
const OURS: &str = "4e44e7e8929f9acc5dcf5b29562c4d27a0fb9396";
const SCRIPTS: &str = "hu.perecix.scripts";
/// With one of these another program can get into it in spite of its signature.
const OPEN_TO_OTHERS: [&str; 4] =
    ["com.apple.security.get-task-allow", "com.apple.security.cs.disable-library-validation", "com.apple.security.cs.allow-dyld-environment-variables", "com.apple.security.cs.disable-executable-page-protection"];

const SOL_LOCAL: i32 = 0;
const LOCAL_PEERTOKEN: i32 = 6;
/// `SecCodeCopySigningInformation`: everything, also of the running copy.
const ALL: u32 = 0xF;
/// The hardened runtime, among the marks of a running program (`cs_blobs.h`).
const CS_VALID: i64 = 0x1;
const CS_GET_TASK_ALLOW: i64 = 0x4;
const CS_RUNTIME: i64 = 0x1_0000;

type Code = *const c_void;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecGuestAttributeAudit: CFStringRef;
    static kSecCodeInfoIdentifier: CFStringRef;
    static kSecCodeInfoTeamIdentifier: CFStringRef;
    static kSecCodeInfoStatus: CFStringRef;
    static kSecCodeInfoEntitlementsDict: CFStringRef;
    fn SecCodeCopyGuestWithAttributes(host: Code, attributes: CFDictionaryRef, flags: u32, guest: *mut Code) -> i32;
    fn SecRequirementCreateWithString(text: CFStringRef, flags: u32, requirement: *mut Code) -> i32;
    fn SecCodeCheckValidity(code: Code, flags: u32, requirement: Code) -> i32;
    fn SecCodeCopySigningInformation(code: Code, flags: u32, information: *mut CFDictionaryRef) -> i32;
}

unsafe extern "C" {
    fn proc_pidpath_audittoken(token: *const [u32; 8], buffer: *mut c_char, size: u32) -> i32;
}

/// Taken over from a function that gives it with a reference of its own.
fn owned(r: Code) -> CFType {
    unsafe { CFType::wrap_under_create_rule(r as CFTypeRef) }
}

/// Whether the running program is what was signed, and by whom the text says.
fn is(code: &CFType, requirement: &str) -> bool {
    unsafe {
        let mut r: Code = std::ptr::null();
        if SecRequirementCreateWithString(CFString::new(requirement).as_concrete_TypeRef(), 0, &mut r) != 0 || r.is_null() {
            return false;
        }
        let r = owned(r);
        SecCodeCheckValidity(code.as_CFTypeRef() as Code, 0, r.as_CFTypeRef() as Code) == 0
    }
}

/// Its identifier and who has signed it, if other programs are kept out of it.
fn signed(token: &[u32; 8]) -> Option<(String, String)> {
    let code = unsafe {
        let bytes = std::slice::from_raw_parts(token.as_ptr().cast::<u8>(), 32);
        let who = CFDictionary::from_CFType_pairs(&[(CFString::wrap_under_get_rule(kSecGuestAttributeAudit).as_CFType(), CFData::from_buffer(bytes).as_CFType())]);
        let mut c: Code = std::ptr::null();
        if SecCodeCopyGuestWithAttributes(std::ptr::null(), who.as_concrete_TypeRef(), 0, &mut c) != 0 || c.is_null() {
            return None;
        }
        owned(c)
    };
    let info: CFDictionary<CFString, CFType> = unsafe {
        let mut i: CFDictionaryRef = std::ptr::null();
        if SecCodeCopySigningInformation(code.as_CFTypeRef() as Code, ALL, &mut i) != 0 || i.is_null() {
            return None;
        }
        CFDictionary::wrap_under_create_rule(i)
    };
    let get = |k: CFStringRef| info.find(unsafe { CFString::wrap_under_get_rule(k) }).map(|v| v.clone());
    let text = |k: CFStringRef| get(k).and_then(|v| v.downcast::<CFString>()).map(|s| s.to_string());
    let (id, team, status, rights) = unsafe { (text(kSecCodeInfoIdentifier)?, text(kSecCodeInfoTeamIdentifier), get(kSecCodeInfoStatus)?, get(kSecCodeInfoEntitlementsDict)) };
    let status = status.downcast::<CFNumber>()?.to_i64()?;
    if status & (CS_VALID | CS_RUNTIME) != CS_VALID | CS_RUNTIME || status & CS_GET_TASK_ALLOW != 0 {
        return None;
    }
    if let Some(r) = rights {
        let r: CFDictionary<CFString, CFType> = unsafe { CFDictionary::wrap_under_get_rule(r.as_CFTypeRef() as CFDictionaryRef) };
        if OPEN_TO_OTHERS.iter().any(|k| r.find(CFString::new(k)).is_some_and(|v| v.downcast::<CFBoolean>() != Some(CFBoolean::false_value()))) {
            return None;
        }
    }
    // It goes into the text of a requirement.
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
        return None;
    }
    if is(&code, &format!("identifier \"{id}\" and certificate leaf = H\"{OURS}\"")) {
        return Some((id, "perecix".into()));
    }
    let team = team.filter(|t| t.len() == 10 && t.chars().all(|c| c.is_ascii_alphanumeric()))?;
    is(&code, &format!("identifier \"{id}\" and anchor apple generic and certificate leaf[subject.OU] = \"{team}\"")).then_some((id, team))
}

pub fn of(socket: super::Channel) -> Result<Caller, String> {
    let (mut token, mut n) = ([0u32; 8], 32 as libc::socklen_t);
    // The number of a process could belong to another one by now, this can't.
    if unsafe { libc::getsockopt(socket, SOL_LOCAL, LOCAL_PEERTOKEN, token.as_mut_ptr().cast(), &mut n) } != 0 || n != 32 {
        return Err(format!("whose it is: {}", std::io::Error::last_os_error()));
    }
    let mut b = [0u8; 4096];
    let n = unsafe { proc_pidpath_audittoken(&token, b.as_mut_ptr().cast(), 4096) };
    if n <= 0 {
        return Err(format!("its file: {}", std::io::Error::last_os_error()));
    }
    let mut c = super::weak(String::from_utf8_lossy(&b[..n as usize]).into_owned());
    if let Some((id, by)) = signed(&token) {
        c.level = Level::Signed;
        c.scripts = by == "perecix" && id == SCRIPTS;
        c.key = format!("signed:{by}:{id}");
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use std::os::fd::AsRawFd;

    #[test]
    fn a_program_that_nobody_has_signed_is_weak() {
        let (a, _b) = std::os::unix::net::UnixStream::pair().unwrap();
        let c = super::of(a.as_raw_fd()).unwrap();
        let me = std::env::current_exe().unwrap().canonicalize().unwrap();
        assert_eq!((c.path.as_str(), c.level, c.scripts), (me.to_str().unwrap(), vault_core::access::Level::Weak, false));
    }
}
