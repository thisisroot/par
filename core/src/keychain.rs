use keyring::Entry;

const SERVICE: &str = "dev.par.browser";

pub fn save_api_key(provider: &str, secret: &str) -> Result<(), String> {
    let entry = Entry::new(SERVICE, provider).map_err(|e| e.to_string())?;
    entry.set_password(secret).map_err(|e| e.to_string())
}

pub fn get_api_key(provider: &str) -> Option<String> {
    Entry::new(SERVICE, provider)
        .and_then(|e| e.get_password())
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn has_api_key(provider: &str) -> bool {
    get_api_key(provider).is_some()
}

pub fn delete_api_key(provider: &str) -> Result<(), String> {
    let entry = Entry::new(SERVICE, provider).map_err(|e| e.to_string())?;
    entry.delete_credential().map_err(|e| e.to_string())
}