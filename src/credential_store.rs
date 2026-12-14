//! Encryption at rest for saved logins.
//!
//! Saved passwords used to sit as plain JSON in `profiles/browser_data.json`.
//! They now live behind the operating system's credential protection:
//!
//! * **Windows** — DPAPI (`CryptProtectData`, current-user scope). The
//!   encrypted blob is base64-encoded into `browser_data.json`; only the same
//!   Windows user on the same machine can decrypt it.
//! * **Linux** — the freedesktop Secret Service (GNOME Keyring / KWallet),
//!   reached through `secret-tool`, the same mechanism `browser_import`
//!   already uses to read Chromium's keyring secret. The password itself is
//!   stored in the keyring; `browser_data.json` only keeps a reference.
//!
//! No new crates: Windows goes through the `windows` crate that is already a
//! dependency (two extra feature flags), and Linux reuses the `secret-tool`
//! subprocess approach already in the codebase. That keeps the binary small
//! and avoids a keyring crate's extra transitive dependencies.
//!
//! The [`SecretBackend`] trait is the test seam: migration logic in
//! `state.rs` is generic over a backend, so tests exercise it with an
//! in-memory fake and synthetic credentials on any platform.

use serde::{Deserialize, Serialize};

/// How one saved password is represented on disk. Never contains plaintext.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "scheme", rename_all = "kebab-case")]
pub enum ProtectedSecret {
    /// Windows DPAPI blob, base64-encoded.
    DpapiV1 { data: String },
    /// Password held by the Linux Secret Service; `account` is the lookup key.
    SecretServiceV1 { account: String },
}

/// Platform credential protection. Implementations must never fall back to
/// returning or storing plaintext: on failure they return `Err` and the
/// caller keeps whatever store it already had.
pub trait SecretBackend {
    /// Protect `password` for the credential identified by `id`.
    fn protect(&self, id: &str, password: &str) -> Result<ProtectedSecret, String>;
    /// Recover the password behind a previously protected secret.
    fn unprotect(&self, secret: &ProtectedSecret) -> Result<String, String>;
    /// Best-effort removal of any OS-side secret (Linux keyring entry).
    /// DPAPI blobs are self-contained, so the default is a no-op.
    fn forget(&self, _secret: &ProtectedSecret) {}

    /// Protect, reusing a previous result for the same id and password
    /// where the backend supports it. Profile saves are debounced but
    /// frequent (every navigation burst), and re-storing every login in
    /// the OS keyring on each one would be wasteful subprocess churn.
    fn protect_cached(&self, id: &str, password: &str) -> Result<ProtectedSecret, String> {
        self.protect(id, password)
    }
}

/// Remove any OS-side secret for a deleted login. On Linux the keyring
/// account is derived from the credential id; DPAPI blobs need no cleanup.
pub fn forget_saved_login(id: &str) {
    PlatformBackend.forget(&ProtectedSecret::SecretServiceV1 {
        account: format!("saved-login:{id}"),
    });
}

/// The backend for the platform this build targets.
pub struct PlatformBackend;

impl SecretBackend for PlatformBackend {
    fn protect(&self, id: &str, password: &str) -> Result<ProtectedSecret, String> {
        #[cfg(target_os = "windows")]
        {
            let _ = id;
            windows_dpapi::protect(password)
        }
        #[cfg(target_os = "linux")]
        {
            linux_secret_service::protect(id, password)
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let _ = (id, password);
            Err("credential encryption is not supported on this platform".to_string())
        }
    }

    fn unprotect(&self, secret: &ProtectedSecret) -> Result<String, String> {
        match secret {
            ProtectedSecret::DpapiV1 { .. } => {
                #[cfg(target_os = "windows")]
                {
                    windows_dpapi::unprotect(secret)
                }
                #[cfg(not(target_os = "windows"))]
                {
                    Err("DPAPI-protected login can only be read on Windows".to_string())
                }
            }
            ProtectedSecret::SecretServiceV1 { .. } => {
                #[cfg(target_os = "linux")]
                {
                    linux_secret_service::unprotect(secret)
                }
                #[cfg(not(target_os = "linux"))]
                {
                    Err("Secret Service login can only be read on Linux".to_string())
                }
            }
        }
    }

    fn forget(&self, secret: &ProtectedSecret) {
        #[cfg(target_os = "linux")]
        linux_secret_service::forget(secret);
        #[cfg(not(target_os = "linux"))]
        let _ = secret;
    }

    fn protect_cached(&self, id: &str, password: &str) -> Result<ProtectedSecret, String> {
        use sha2::{Digest, Sha256};
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};

        static CACHE: OnceLock<Mutex<HashMap<(String, String), ProtectedSecret>>> =
            OnceLock::new();
        // Key on a hash so the cache never holds a second plaintext copy.
        let key = (
            id.to_string(),
            format!("{:x}", Sha256::digest(password.as_bytes())),
        );
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(guard) = cache.lock()
            && let Some(secret) = guard.get(&key)
        {
            return Ok(secret.clone());
        }
        let secret = self.protect(id, password)?;
        if let Ok(mut guard) = cache.lock() {
            guard.insert(key, secret.clone());
        }
        Ok(secret)
    }
}

#[cfg(target_os = "windows")]
mod windows_dpapi {
    use super::ProtectedSecret;
    use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
    use windows::Win32::Foundation::HLOCAL;
    use windows::Win32::System::Memory::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;

    /// App-specific optional entropy: binds blobs to GridCade so a blob
    /// copied into another app's DPAPI call does not decrypt there.
    const ENTROPY: &[u8] = b"GridCade saved logins v1";

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr() as *mut u8,
        }
    }

    fn take_blob(out: &CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let bytes = unsafe {
            std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec()
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void)));
        }
        bytes
    }

    pub fn protect(password: &str) -> Result<ProtectedSecret, String> {
        let input = blob(password.as_bytes());
        let entropy = blob(ENTROPY);
        let mut output = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
        .map_err(|e| format!("DPAPI encrypt failed: {e}"))?;
        Ok(ProtectedSecret::DpapiV1 {
            data: BASE64.encode(take_blob(&output)),
        })
    }

    pub fn unprotect(secret: &ProtectedSecret) -> Result<String, String> {
        let ProtectedSecret::DpapiV1 { data } = secret else {
            return Err("not a DPAPI-protected secret".to_string());
        };
        let cipher = BASE64
            .decode(data)
            .map_err(|e| format!("DPAPI blob is not valid base64: {e}"))?;
        let input = blob(&cipher);
        let entropy = blob(ENTROPY);
        let mut output = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        }
        .map_err(|e| format!("DPAPI decrypt failed: {e}"))?;
        String::from_utf8(take_blob(&output))
            .map_err(|_| "DPAPI decrypted to invalid UTF-8".to_string())
    }
}

#[cfg(target_os = "linux")]
mod linux_secret_service {
    use super::ProtectedSecret;
    use std::io::Write;
    use std::process::{Command, Stdio};

    const SERVICE: &str = "gridcade";

    fn account_for(id: &str) -> String {
        format!("saved-login:{id}")
    }

    pub fn protect(id: &str, password: &str) -> Result<ProtectedSecret, String> {
        let account = account_for(id);
        // `secret-tool store` reads the secret from stdin, so the password
        // never appears in the process list.
        let mut child = Command::new("secret-tool")
            .args([
                "store",
                "--label=GridCade saved login",
                "service",
                SERVICE,
                "account",
                &account,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not run secret-tool (is libsecret installed?): {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(password.as_bytes())
                .map_err(|e| format!("could not pass secret to secret-tool: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| format!("secret-tool store failed: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "secret-tool store failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(ProtectedSecret::SecretServiceV1 { account })
    }

    pub fn unprotect(secret: &ProtectedSecret) -> Result<String, String> {
        let ProtectedSecret::SecretServiceV1 { account } = secret else {
            return Err("not a Secret Service secret".to_string());
        };
        let out = Command::new("secret-tool")
            .args(["lookup", "service", SERVICE, "account", account])
            .output()
            .map_err(|e| format!("could not run secret-tool (is libsecret installed?): {e}"))?;
        if !out.status.success() {
            return Err("saved login not found in the keyring".to_string());
        }
        // secret-tool prints the secret followed by a newline. Passwords are
        // single-line here (they come from login forms), so trim one newline.
        let text = String::from_utf8_lossy(&out.stdout);
        Ok(text.strip_suffix('\n').unwrap_or(&text).to_string())
    }

    pub fn forget(secret: &ProtectedSecret) {
        if let ProtectedSecret::SecretServiceV1 { account } = secret {
            let _ = Command::new("secret-tool")
                .args(["clear", "service", SERVICE, "account", account])
                .output();
        }
    }
}

#[cfg(test)]
pub mod test_support {
    use super::{ProtectedSecret, SecretBackend};
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// In-memory backend for tests. "Encryption" is a reversible XOR so the
    /// stored form provably differs from the synthetic plaintext; it makes
    /// no security claim and only exists under `cfg(test)`.
    #[derive(Default)]
    pub struct FakeBackend {
        store: Mutex<HashMap<String, String>>,
        pub fail: bool,
    }

    impl FakeBackend {
        pub fn failing() -> Self {
            Self {
                store: Mutex::new(HashMap::new()),
                fail: true,
            }
        }
    }

    fn scramble(password: &str) -> String {
        use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
        let bytes: Vec<u8> = password.bytes().map(|b| b ^ 0x5a).collect();
        BASE64.encode(bytes)
    }

    fn unscramble(data: &str) -> Result<String, String> {
        use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
        let bytes = BASE64.decode(data).map_err(|e| e.to_string())?;
        String::from_utf8(bytes.iter().map(|b| b ^ 0x5a).collect())
            .map_err(|e| e.to_string())
    }

    impl SecretBackend for FakeBackend {
        fn protect(&self, id: &str, password: &str) -> Result<ProtectedSecret, String> {
            if self.fail {
                return Err("fake backend failure".to_string());
            }
            let account = format!("saved-login:{id}");
            self.store
                .lock()
                .unwrap()
                .insert(account.clone(), scramble(password));
            Ok(ProtectedSecret::SecretServiceV1 { account })
        }

        fn unprotect(&self, secret: &ProtectedSecret) -> Result<String, String> {
            if self.fail {
                return Err("fake backend failure".to_string());
            }
            match secret {
                ProtectedSecret::SecretServiceV1 { account } => self
                    .store
                    .lock()
                    .unwrap()
                    .get(account)
                    .map(|data| unscramble(data))
                    .transpose()?
                    .ok_or_else(|| "not in fake store".to_string()),
                ProtectedSecret::DpapiV1 { data } => unscramble(data),
            }
        }

        fn forget(&self, secret: &ProtectedSecret) {
            if let ProtectedSecret::SecretServiceV1 { account } = secret {
                self.store.lock().unwrap().remove(account);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::FakeBackend;
    use super::{ProtectedSecret, SecretBackend};

    #[test]
    fn fake_backend_round_trip_hides_plaintext() {
        let backend = FakeBackend::default();
        let secret = backend
            .protect("cred-test-1", "synthetic-password-1")
            .unwrap();
        let serialized = serde_json::to_string(&secret).unwrap();
        assert!(!serialized.contains("synthetic-password-1"));
        assert_eq!(
            backend.unprotect(&secret).unwrap(),
            "synthetic-password-1"
        );
    }

    #[test]
    fn protected_secret_json_shape_is_stable() {
        let secret: ProtectedSecret = serde_json::from_str(
            r#"{"scheme":"dpapi-v1","data":"AAEC"}"#,
        )
        .unwrap();
        assert_eq!(
            secret,
            ProtectedSecret::DpapiV1 {
                data: "AAEC".to_string()
            }
        );
        let secret: ProtectedSecret = serde_json::from_str(
            r#"{"scheme":"secret-service-v1","account":"saved-login:cred-1"}"#,
        )
        .unwrap();
        assert_eq!(
            secret,
            ProtectedSecret::SecretServiceV1 {
                account: "saved-login:cred-1".to_string()
            }
        );
    }
}
