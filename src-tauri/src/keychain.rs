use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};

const SERVICE: &str = "com.vaultclip";
const ACCOUNT: &str = "db-key";

#[derive(Debug)]
pub enum KeychainError {
    AccessDenied(String),
    StoreFailed(String),
}

impl std::fmt::Display for KeychainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KeychainError::AccessDenied(msg) => write!(f, "Keychain access denied: {}", msg),
            KeychainError::StoreFailed(msg) => write!(f, "Keychain store failed: {}", msg),
        }
    }
}

impl std::error::Error for KeychainError {}

/// Internal helper that accepts custom service/account for testing.
pub fn get_or_create_key_with(service: &str, account: &str) -> Result<Vec<u8>, KeychainError> {
    match get_generic_password(service, account) {
        Ok(key_bytes) => {
            if key_bytes.len() == 32 {
                Ok(key_bytes.to_vec())
            } else {
                let _ = delete_generic_password(service, account);
                generate_and_store_key(service, account)
            }
        }
        Err(e) => {
            let err_str = e.to_string();
            if err_str.contains("not be found") || err_str.contains("item not found") || err_str.contains("errSecItemNotFound") {
                generate_and_store_key(service, account)
            } else {
                Err(KeychainError::AccessDenied(err_str))
            }
        }
    }
}

fn generate_and_store_key(service: &str, account: &str) -> Result<Vec<u8>, KeychainError> {
    let mut key = [0u8; 32];
    getrandom::getrandom(&mut key).map_err(|e| KeychainError::StoreFailed(e.to_string()))?;

    set_generic_password(service, account, &key)
        .map_err(|e| KeychainError::StoreFailed(e.to_string()))?;

    Ok(key.to_vec())
}

/// Retrieve the existing DB encryption key from Keychain, or generate and store a new one.
/// Returns the raw 32-byte key.
pub fn get_or_create_key() -> Result<Vec<u8>, KeychainError> {
    get_or_create_key_with(SERVICE, ACCOUNT)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SERVICE: &str = "com.vaultclip.test";
    const TEST_ACCOUNT: &str = "db-key-test";

    fn cleanup_test_key() {
        let _ = delete_generic_password(TEST_SERVICE, TEST_ACCOUNT);
    }

    #[test]
    fn test_generates_32_byte_key_when_none_exists() {
        cleanup_test_key();
        let key = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        assert_eq!(key.len(), 32, "Key must be 256 bits (32 bytes)");
        cleanup_test_key();
    }

    #[test]
    fn test_returns_same_key_on_subsequent_calls() {
        cleanup_test_key();
        let key1 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        let key2 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        assert_eq!(key1, key2, "Must return the same key on repeated calls");
        cleanup_test_key();
    }

    #[test]
    fn test_generated_keys_are_random() {
        cleanup_test_key();
        let key1 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        cleanup_test_key();
        let key2 = get_or_create_key_with(TEST_SERVICE, TEST_ACCOUNT).unwrap();
        assert_ne!(key1, key2, "Separately generated keys must differ");
        cleanup_test_key();
    }
}
