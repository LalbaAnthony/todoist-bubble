//! The API token in the OS keyring (docs/specs.md, sections 6.5 and 6.7): Windows Credential
//! Manager, or the Secret Service on Linux; service `todoist-bubble`, account `api-token`.
//!
//! Every call blocks. On Linux the Secret Service client runs its own tokio runtime, so the calls
//! must not run on an async task: at startup they run on the main thread, afterwards on a blocking
//! thread of the engine.

use std::sync::Arc;

use bubble_core::TokenVault;
use keyring_core::{CredentialStore, Entry};
use todoist_api::ApiToken;

const SERVICE: &str = "todoist-bubble";
const ACCOUNT: &str = "api-token";

pub struct TokenStore {
    entry: Entry,
}

impl TokenStore {
    /// Opens the keyring. On Linux, fails when no Secret Service runs.
    pub fn open() -> Result<Self, String> {
        let store = platform_store()?;
        let entry = Entry::new_in_store(&store, SERVICE, ACCOUNT).map_err(|err| err.to_string())?;
        Ok(Self { entry })
    }

    /// The stored token, `None` before the first sign-in. Unlocking a locked Secret Service
    /// collection may show a prompt.
    pub fn load(&self) -> Result<Option<ApiToken>, String> {
        match self.entry.get_password() {
            Ok(token) => Ok(Some(ApiToken::new(token))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(err) => Err(err.to_string()),
        }
    }
}

impl TokenVault for TokenStore {
    fn save(&self, token: &ApiToken) -> Result<(), String> {
        self.entry
            .set_password(token.expose())
            .map_err(|err| err.to_string())
    }

    fn delete(&self) -> Result<(), String> {
        match self.entry.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(err) => Err(err.to_string()),
        }
    }
}

#[cfg(windows)]
fn platform_store() -> Result<Arc<CredentialStore>, String> {
    let store: Arc<CredentialStore> =
        windows_native_keyring_store::Store::new().map_err(|err| err.to_string())?;
    Ok(store)
}

#[cfg(target_os = "linux")]
fn platform_store() -> Result<Arc<CredentialStore>, String> {
    let store: Arc<CredentialStore> =
        zbus_secret_service_keyring_store::Store::new().map_err(|err| err.to_string())?;
    Ok(store)
}
