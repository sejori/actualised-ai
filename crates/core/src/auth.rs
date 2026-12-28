#[cfg(not(target_arch = "wasm32"))]
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};

#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Clone, Serialize, Deserialize)]
struct UserRecord {
    id: String,
    email: String,
    pass_hash: String,
    token: String,
    #[serde(default)]
    telegram_chat_id: Option<i64>,
}

#[cfg(not(target_arch = "wasm32"))]
fn users_file_path(db_path: &str) -> Option<PathBuf> {
    if db_path.is_empty() || db_path == "mem://" {
        return None;
    }
    let cleaned = db_path
        .trim_start_matches("file://")
        .trim_start_matches("json://")
        .trim_start_matches("surrealkv://");
    let base = Path::new(cleaned);
    if base.extension().and_then(|e| e.to_str()) == Some("json") {
        Some(base.parent().unwrap_or_else(|| Path::new(".")).join("users.json"))
    } else {
        Some(base.join("users.json"))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn simple_pass_hash(email: &str, pass: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    email.trim().to_lowercase().hash(&mut hasher);
    pass.hash(&mut hasher);
    format!("v1:{:016x}", hasher.finish())
}

#[cfg(not(target_arch = "wasm32"))]
fn load_users(path: &Path) -> HashMap<String, UserRecord> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn save_users(path: &Path, users: &HashMap<String, UserRecord>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let raw = serde_json::to_string_pretty(users).map_err(|e| e.to_string())?;
    std::fs::write(path, raw).map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn signup(db_path: &str, email: &str, pass: &str) -> Result<String, String> {
    let email_key = email.trim().to_lowercase();
    if email_key.is_empty() || pass.is_empty() {
        return Err("Email and password are required".to_string());
    }
    let token = format!("tok_{}", uuid::Uuid::new_v4().simple());
    if let Some(path) = users_file_path(db_path) {
        let mut users = load_users(&path);
        if users.contains_key(&email_key) {
            return Err("User already exists".to_string());
        }
        users.insert(
            email_key.clone(),
            UserRecord {
                id: format!("user_{}", uuid::Uuid::new_v4().simple()),
                email: email_key,
                pass_hash: simple_pass_hash(email, pass),
                token: token.clone(),
                telegram_chat_id: None,
            },
        );
        save_users(&path, &users)?;
    }
    Ok(token)
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn signin(db_path: &str, email: &str, pass: &str) -> Result<String, String> {
    let email_key = email.trim().to_lowercase();
    let Some(path) = users_file_path(db_path) else {
        return Ok(format!("tok_{}", uuid::Uuid::new_v4().simple()));
    };
    let users = load_users(&path);
    let user = users
        .get(&email_key)
        .ok_or_else(|| "Invalid email or password".to_string())?;
    if user.pass_hash != simple_pass_hash(email, pass) {
        return Err("Invalid email or password".to_string());
    }
    Ok(user.token.clone())
}
