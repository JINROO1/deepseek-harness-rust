use std::collections::HashMap;

/// Almacén en memoria / puente hacia Android Keystore vía JNI.
#[derive(Default)]
pub struct CredentialStore {
    secrets: HashMap<String, String>,
}

impl CredentialStore {
    pub fn set(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.secrets.insert(key.into(), value.into());
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.secrets.get(key).map(|s| s.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_credential_store() {
        let mut store = CredentialStore::default();
        store.set("deepseek_api_key", "sk-test");
        assert_eq!(store.get("deepseek_api_key"), Some("sk-test"));
    }
}
