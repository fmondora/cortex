//! T18b: where the MCP registry's secret values live. Never in a JSON file, never in a log, never on a
//! command line: the registry keeps only `{ "secretRef": "<entryId>/<KEY>" }`, the value is here.
//!
//! - [`KeychainStore`] (the app): a generic password in the macOS login Keychain, service
//!   [`KEYCHAIN_SERVICE`], account `<entryId>/<KEY>` (crate `security-framework`).
//!   [`CredentialManagerStore`] on Windows (T27c): a generic credential, target
//!   `<KEYCHAIN_SERVICE>/<entryId>/<KEY>` (`platform::secrets`).
//! - [`MemoryStore`] (unit and integration tests) and [`FileStore`] (smokes: a JSON file in `/tmp`,
//!   mode 0600), chosen with `CORTEX_SECRET_BACKEND=memory` or `file:/tmp/<file>`, **debug builds
//!   only**. A file outside `/tmp` is refused; a refused or unknown value gives [`Unavailable`], never
//!   the Keychain: a test run never touches the user's Keychain.

use crate::error::{CortexError, CortexResult};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const KEYCHAIN_SERVICE: &str = "dev.mondora.cortex.mcp";
pub const ENV_BACKEND: &str = "CORTEX_SECRET_BACKEND";

pub trait SecretStore: Send + Sync {
    fn set(&self, account: &str, value: &str) -> CortexResult<()>;
    /// `None` = no such secret.
    fn get(&self, account: &str) -> CortexResult<Option<String>>;
    /// Removing a secret that is not there is fine.
    fn delete(&self, account: &str) -> CortexResult<()>;
    /// `keychain`, `memory`, `file` or `unavailable` (shown in the UI, never a path or a value).
    fn kind(&self) -> &'static str;
}

/// The account of a secret: `<entryId>/<KEY>` (headers: `<entryId>/header:<Name>`).
pub fn account(entry_id: &str, key: &str) -> String {
    format!("{entry_id}/{key}")
}

/* ---------- System store (production) ---------- */

/// The system store's error as the registry shows it: «<store>: could not <verb> the secret (<code>).»
fn store_error(e: crate::platform::secrets::StoreError, verb: &str) -> CortexError {
    use crate::platform::secrets::{reset_by_this_update, StoreError, RESET_BY_UPDATE, STORE_NAME};
    // T35c (review M3): after an in-app update of an ad-hoc build the Keychain no longer trusts Cortex.
    if reset_by_this_update(e) {
        return CortexError::Io(RESET_BY_UPDATE.into());
    }
    match e {
        StoreError::Unavailable => CortexError::NotAvailable("No Keychain on this system.".into()),
        StoreError::Os(code) => CortexError::Io(format!(
            "{STORE_NAME}: could not {verb} the secret ({code})."
        )),
    }
}

fn system_set(account: &str, value: &str) -> CortexResult<()> {
    crate::platform::secrets::set(KEYCHAIN_SERVICE, account, value)
        .map_err(|e| store_error(e, "save"))
}

fn system_get(account: &str) -> CortexResult<Option<String>> {
    crate::platform::secrets::get(KEYCHAIN_SERVICE, account).map_err(|e| store_error(e, "read"))
}

fn system_delete(account: &str) -> CortexResult<()> {
    crate::platform::secrets::delete(KEYCHAIN_SERVICE, account)
        .map_err(|e| store_error(e, "remove"))
}

/// macOS: the login Keychain (elsewhere but Windows: «No Keychain on this system.»).
pub struct KeychainStore;

impl SecretStore for KeychainStore {
    fn set(&self, account: &str, value: &str) -> CortexResult<()> {
        system_set(account, value)
    }
    fn get(&self, account: &str) -> CortexResult<Option<String>> {
        system_get(account)
    }
    fn delete(&self, account: &str) -> CortexResult<()> {
        system_delete(account)
    }
    fn kind(&self) -> &'static str {
        "keychain"
    }
}

/// Windows: the Credential Manager, target `<KEYCHAIN_SERVICE>/<account>`. Its kind stays
/// `keychain`: the UI value names «the system's secret store», not the product.
pub struct CredentialManagerStore;

impl SecretStore for CredentialManagerStore {
    fn set(&self, account: &str, value: &str) -> CortexResult<()> {
        system_set(account, value)
    }
    fn get(&self, account: &str) -> CortexResult<Option<String>> {
        system_get(account)
    }
    fn delete(&self, account: &str) -> CortexResult<()> {
        system_delete(account)
    }
    fn kind(&self) -> &'static str {
        "keychain"
    }
}

/// The production store of this system.
fn system_store() -> Box<dyn SecretStore> {
    if crate::platform::secrets::CREDENTIAL_MANAGER {
        Box::new(CredentialManagerStore)
    } else {
        Box::new(KeychainStore)
    }
}

/* ---------- Memory (tests) ---------- */

#[derive(Default)]
pub struct MemoryStore {
    map: Mutex<BTreeMap<String, String>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Every stored value (tests: to look for leaks elsewhere).
    pub fn values(&self) -> Vec<String> {
        self.map
            .lock()
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn accounts(&self) -> Vec<String> {
        self.map
            .lock()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    }
}

impl SecretStore for MemoryStore {
    fn set(&self, account: &str, value: &str) -> CortexResult<()> {
        self.map
            .lock()
            .map_err(|_| CortexError::Io("secret store poisoned".into()))?
            .insert(account.into(), value.into());
        Ok(())
    }
    fn get(&self, account: &str) -> CortexResult<Option<String>> {
        Ok(self
            .map
            .lock()
            .map_err(|_| CortexError::Io("secret store poisoned".into()))?
            .get(account)
            .cloned())
    }
    fn delete(&self, account: &str) -> CortexResult<()> {
        self.map
            .lock()
            .map_err(|_| CortexError::Io("secret store poisoned".into()))?
            .remove(account);
        Ok(())
    }
    fn kind(&self) -> &'static str {
        "memory"
    }
}

/* ---------- File in /tmp (smokes) ---------- */

/// A JSON object `{account: value}` in a file under `/tmp`, mode 0600. Only for smokes.
pub struct FileStore {
    path: PathBuf,
    lock: Mutex<()>,
}

/// `/tmp/...` or `/private/tmp/...`, with no `..`: the only places a [`FileStore`] may live. Windows:
/// also under `%TEMP%` (review fix T27 S7, [`crate::platform::paths::is_scratch`]; never on macOS).
pub fn in_tmp(path: &Path) -> bool {
    let s = path.to_string_lossy();
    ((s.starts_with("/tmp/") || s.starts_with("/private/tmp/"))
        && !path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)))
        || crate::platform::paths::is_scratch(path)
}

impl FileStore {
    pub fn new(path: &Path) -> CortexResult<Self> {
        if !in_tmp(path) {
            return Err(CortexError::NotAvailable(
                "The file secret store is only allowed under /tmp.".into(),
            ));
        }
        Ok(FileStore {
            path: path.to_path_buf(),
            lock: Mutex::new(()),
        })
    }

    fn read(&self) -> BTreeMap<String, String> {
        std::fs::read(&self.path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn write(&self, map: &BTreeMap<String, String>) -> CortexResult<()> {
        use crate::platform::fs_safety;
        use std::io::Write;
        let tmp = self.path.with_extension("tmp");
        let bytes = serde_json::to_vec(map).map_err(|e| CortexError::Io(e.to_string()))?;
        let mut f = fs_safety::open_private(
            &tmp,
            fs_safety::PrivateOpen {
                truncate: true,
                ..Default::default()
            },
        )
        .map_err(|e| CortexError::io("secret file", &e))?;
        f.write_all(&bytes)
            .map_err(|e| CortexError::io("secret file", &e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| CortexError::io("secret file", &e))
    }
}

impl SecretStore for FileStore {
    fn set(&self, account: &str, value: &str) -> CortexResult<()> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.read();
        m.insert(account.into(), value.into());
        self.write(&m)
    }
    fn get(&self, account: &str) -> CortexResult<Option<String>> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        Ok(self.read().get(account).cloned())
    }
    fn delete(&self, account: &str) -> CortexResult<()> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = self.read();
        if m.remove(account).is_some() {
            self.write(&m)?;
        }
        Ok(())
    }
    fn kind(&self) -> &'static str {
        "file"
    }
}

/* ---------- Refused ---------- */

/// A backend asked for but refused: every operation fails with the reason (never the Keychain).
pub struct Unavailable(pub String);

impl SecretStore for Unavailable {
    fn set(&self, _: &str, _: &str) -> CortexResult<()> {
        Err(CortexError::NotAvailable(self.0.clone()))
    }
    fn get(&self, _: &str) -> CortexResult<Option<String>> {
        Err(CortexError::NotAvailable(self.0.clone()))
    }
    fn delete(&self, _: &str) -> CortexResult<()> {
        Err(CortexError::NotAvailable(self.0.clone()))
    }
    fn kind(&self) -> &'static str {
        "unavailable"
    }
}

/// The backend for a value of `CORTEX_SECRET_BACKEND` (`None` = not set). `debug` = a debug build;
/// `test_run` = a debug run with `CORTEX_SMOKE` or a data folder in /tmp. The Keychain only when the
/// variable is not set and this is not a test run: a release build with the variable set refuses
/// (never a silent Keychain), and so does a test run without it.
pub fn backend_for(value: Option<&str>, debug: bool, test_run: bool) -> Box<dyn SecretStore> {
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        if debug && test_run {
            return Box::new(Unavailable(format!(
                "A test run (CORTEX_SMOKE or a data folder in /tmp) does not use the Keychain: set {ENV_BACKEND}=memory or file:/tmp/…."
            )));
        }
        return system_store();
    };
    if !debug {
        return Box::new(Unavailable(format!(
            "{ENV_BACKEND} is only for debug builds: unset it to use the Keychain."
        )));
    }
    if v == "memory" {
        return Box::new(MemoryStore::new());
    }
    if let Some(p) = v.strip_prefix("file:") {
        return match FileStore::new(Path::new(p)) {
            Ok(f) => Box::new(f),
            Err(e) => Box::new(Unavailable(e.message().to_string())),
        };
    }
    Box::new(Unavailable(format!(
        "Unknown {ENV_BACKEND}: use “memory” or “file:/tmp/…”."
    )))
}

/// The app's backend, from the environment and the data folder.
pub fn from_env(data_dir: &Path) -> Box<dyn SecretStore> {
    let test_run = std::env::var_os("CORTEX_SMOKE").is_some() || in_tmp(data_dir);
    backend_for(
        std::env::var(ENV_BACKEND).ok().as_deref(),
        cfg!(debug_assertions),
        test_run,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_store_only_in_tmp() {
        assert!(FileStore::new(Path::new("/Users/x/secrets.json")).is_err());
        assert!(FileStore::new(Path::new("/tmp/../etc/x")).is_err());
        assert!(FileStore::new(Path::new("/tmp/cortex-secrets.json")).is_ok());
        assert!(FileStore::new(Path::new("/private/tmp/cortex-secrets.json")).is_ok());
    }

    #[test]
    fn backend_choice_never_falls_back_to_the_keychain_when_asked_for_a_test_one() {
        assert_eq!(backend_for(Some("memory"), true, true).kind(), "memory");
        assert_eq!(
            backend_for(Some("file:/tmp/x.json"), true, true).kind(),
            "file"
        );
        assert_eq!(
            backend_for(Some("file:/Users/x/s.json"), true, false).kind(),
            "unavailable"
        );
        assert_eq!(
            backend_for(Some("vault"), true, false).kind(),
            "unavailable"
        );
        // A release build with the variable refuses; a test run without it refuses.
        assert_eq!(
            backend_for(Some("memory"), false, false).kind(),
            "unavailable"
        );
        assert_eq!(backend_for(None, true, true).kind(), "unavailable");
        // No variable, not a test run = Keychain (the store is only built, never used here).
        assert_eq!(backend_for(None, true, false).kind(), "keychain");
        assert_eq!(backend_for(None, false, true).kind(), "keychain");
    }

    #[test]
    fn memory_and_file_round_trip() {
        let m = MemoryStore::new();
        m.set("E/KEY", "v").unwrap();
        assert_eq!(m.get("E/KEY").unwrap().as_deref(), Some("v"));
        m.delete("E/KEY").unwrap();
        assert_eq!(m.get("E/KEY").unwrap(), None);
        let dir = tempfile::Builder::new()
            .prefix("cortex-t18b-secrets")
            .tempdir_in(crate::platform::paths::test_tmp())
            .unwrap();
        let f = FileStore::new(&dir.path().join("s.json")).unwrap();
        f.set("E/KEY", "v2").unwrap();
        assert_eq!(f.get("E/KEY").unwrap().as_deref(), Some("v2"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("s.json"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0);
        }
        f.delete("E/KEY").unwrap();
        assert_eq!(f.get("E/KEY").unwrap(), None);
    }
}
