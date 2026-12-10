//! The system's secret store (I28, T27c), under the MCP registry's `SecretStore`.
//!
//! macOS: a generic password in the login Keychain (crate `security-framework`), unchanged.
//! Windows: a generic credential in the Credential Manager (`CredWriteW`/`CredReadW`/`CredDeleteW`),
//! target `<service>/<account>`, persisted on this machine for this user. Compiled, not run.
//! Other systems: no store.

/// Why the system store refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    /// No secret store on this system.
    Unavailable,
    /// The store's own error code (`OSStatus` on macOS, Win32 error on Windows).
    Os(i64),
}

pub use imp::{delete, get, set, CREDENTIAL_MANAGER, STORE_NAME};

#[cfg(target_os = "macos")]
mod imp {
    use super::StoreError;

    pub const STORE_NAME: &str = "Keychain";
    pub const CREDENTIAL_MANAGER: bool = false;
    const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

    pub fn set(service: &str, account: &str, value: &str) -> Result<(), StoreError> {
        security_framework::passwords::set_generic_password(service, account, value.as_bytes())
            .map_err(|e| StoreError::Os(e.code() as i64))
    }

    pub fn get(service: &str, account: &str) -> Result<Option<String>, StoreError> {
        match security_framework::passwords::get_generic_password(service, account) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(None),
            Err(e) => Err(StoreError::Os(e.code() as i64)),
        }
    }

    pub fn delete(service: &str, account: &str) -> Result<(), StoreError> {
        match security_framework::passwords::delete_generic_password(service, account) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(()),
            Err(e) => Err(StoreError::Os(e.code() as i64)),
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::StoreError;

    pub const STORE_NAME: &str = "Keychain";
    pub const CREDENTIAL_MANAGER: bool = false;

    pub fn set(_: &str, _: &str, _: &str) -> Result<(), StoreError> {
        Err(StoreError::Unavailable)
    }
    pub fn get(_: &str, _: &str) -> Result<Option<String>, StoreError> {
        Err(StoreError::Unavailable)
    }
    pub fn delete(_: &str, _: &str) -> Result<(), StoreError> {
        Err(StoreError::Unavailable)
    }
}

#[cfg(windows)]
mod imp {
    use super::StoreError;
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_NOT_FOUND};
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    pub const STORE_NAME: &str = "Credential Manager";
    pub const CREDENTIAL_MANAGER: bool = true;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn target(service: &str, account: &str) -> Vec<u16> {
        wide(&format!("{service}/{account}"))
    }

    fn last() -> StoreError {
        // SAFETY: reads the thread's last error.
        StoreError::Os(unsafe { GetLastError() } as i64)
    }

    pub fn set(service: &str, account: &str, value: &str) -> Result<(), StoreError> {
        let mut target = target(service, account);
        let mut user = wide(account);
        let mut blob = value.as_bytes().to_vec();
        // SAFETY: every pointer lives for the call; the struct is otherwise zeroed.
        unsafe {
            let mut c: CREDENTIALW = std::mem::zeroed();
            c.Type = CRED_TYPE_GENERIC;
            c.TargetName = target.as_mut_ptr();
            c.UserName = user.as_mut_ptr();
            c.CredentialBlobSize = blob.len() as u32;
            c.CredentialBlob = blob.as_mut_ptr();
            c.Persist = CRED_PERSIST_LOCAL_MACHINE;
            if CredWriteW(&c, 0) == 0 {
                return Err(last());
            }
        }
        Ok(())
    }

    pub fn get(service: &str, account: &str) -> Result<Option<String>, StoreError> {
        let target = target(service, account);
        // SAFETY: CredReadW allocates the credential, read then freed with CredFree.
        unsafe {
            let mut c: *mut CREDENTIALW = std::ptr::null_mut();
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut c) == 0 {
                let e = GetLastError();
                return if e == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(StoreError::Os(e as i64))
                };
            }
            let cred = &*c;
            let bytes = if cred.CredentialBlob.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            };
            let value = String::from_utf8_lossy(bytes).into_owned();
            CredFree(c as *const std::ffi::c_void);
            Ok(Some(value))
        }
    }

    pub fn delete(service: &str, account: &str) -> Result<(), StoreError> {
        let target = target(service, account);
        // SAFETY: a NUL-terminated target name.
        if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
            // SAFETY: reads the thread's last error.
            let e = unsafe { GetLastError() };
            if e != ERROR_NOT_FOUND {
                return Err(StoreError::Os(e as i64));
            }
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    /// A throw-away target name, deleted at the end (CI only).
    #[test]
    fn a_secret_is_saved_read_and_removed_in_the_credential_manager() {
        let service = format!(
            "dev.mondora.cortex.test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        );
        let account = "entry/KEY";
        assert_eq!(super::get(&service, account), Ok(None));
        super::set(&service, account, "s3cret-ü").unwrap();
        assert_eq!(
            super::get(&service, account),
            Ok(Some("s3cret-ü".to_string()))
        );
        super::set(&service, account, "second").unwrap();
        assert_eq!(
            super::get(&service, account),
            Ok(Some("second".to_string()))
        );
        super::delete(&service, account).unwrap();
        assert_eq!(super::get(&service, account), Ok(None));
        super::delete(&service, account).unwrap();
    }
}
