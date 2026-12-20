//! Multi-application API key manager stored as SHA-256 hashes in a chmod-0600 JSON file.
//! Raw keys are returned only once on creation and never written to disk or logs.

use crate::config::random_hex_token;
use crate::state::unix_now;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiKeyRecord {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub hash_sha256: String,
    pub enabled: bool,
    pub allow_llm: bool,
    pub allow_tts: bool,
    pub allow_wake: bool,
    pub allow_external_failover: bool,
    pub rate_limit_rpm: u32,
    pub expires_at: Option<u64>,
    pub created_at: u64,
    pub last_used_at: Option<u64>,
    pub request_count: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
}

impl ApiKeyRecord {
    pub fn to_public_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "prefix": self.prefix,
            "enabled": self.enabled,
            "allow_llm": self.allow_llm,
            "allow_tts": self.allow_tts,
            "allow_wake": self.allow_wake,
            "allow_external_failover": self.allow_external_failover,
            "rate_limit_rpm": self.rate_limit_rpm,
            "expires_at": self.expires_at,
            "created_at": self.created_at,
            "last_used_at": self.last_used_at,
            "request_count": self.request_count,
            "prompt_tokens": self.prompt_tokens,
            "completion_tokens": self.completion_tokens,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthOutcome {
    Primary,
    AppKey {
        id: String,
        name: String,
        allow_wake: bool,
        allow_external_failover: bool,
    },
    Unauthorized,
    Forbidden(&'static str),
    RateLimited,
}

pub struct KeyStore {
    path: PathBuf,
    records: Vec<ApiKeyRecord>,
    windows: HashMap<String, VecDeque<Instant>>,
}

impl KeyStore {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("secrets").join("api_keys.json");
        let records = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<ApiKeyRecord>>(&s).ok())
            .unwrap_or_default();
        Self {
            path,
            records,
            windows: HashMap::new(),
        }
    }

    fn save(&self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
        let data = serde_json::to_vec_pretty(&self.records).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension(format!("tmp-{}", random_hex_token(6)));
        let mut f = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        f.write_all(&data).map_err(|e| e.to_string())?;
        let _ = f.sync_all();
        drop(f);
        fs::rename(&tmp, &self.path).map_err(|e| e.to_string())?;
        let _ = fs::set_permissions(&self.path, fs::Permissions::from_mode(0o600));
        Ok(())
    }

    pub fn list_public_json(&self) -> Value {
        json!({
            "keys": self.records.iter().map(ApiKeyRecord::to_public_json).collect::<Vec<_>>()
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create(
        &mut self,
        name: &str,
        allow_llm: bool,
        allow_tts: bool,
        allow_wake: bool,
        allow_external_failover: bool,
        rate_limit_rpm: u32,
        expires_in_days: Option<u64>,
    ) -> Result<(String, Value), String> {
        let clean_name = name.trim();
        if clean_name.is_empty() {
            return Err("API key name is required".into());
        }
        if clean_name.len() > 64 {
            return Err("API key name must be 64 characters or fewer".into());
        }
        if !allow_llm && !allow_tts {
            return Err("Select at least one channel (LLM or TTS)".into());
        }
        let slug: String = clean_name
            .to_ascii_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(16)
            .collect();
        let slug = if slug.is_empty() { "app".to_string() } else { slug };
        let secret = random_hex_token(12); // 24 hex chars (96 bits)
        let raw_key = format!("sk-koino-{slug}-{secret}");
        let prefix = format!("sk-koino-{slug}-••••{}", &secret[secret.len() - 4..]);
        let now = unix_now();
        let expires_at = expires_in_days
            .filter(|d| *d > 0)
            .map(|d| now.saturating_add(d.saturating_mul(86_400)));
        let record = ApiKeyRecord {
            id: format!("key-{}", random_hex_token(6)),
            name: clean_name.to_string(),
            prefix,
            hash_sha256: sha256_hex(raw_key.as_bytes()),
            enabled: true,
            allow_llm,
            allow_tts,
            allow_wake,
            allow_external_failover,
            rate_limit_rpm: rate_limit_rpm.clamp(0, 6000),
            expires_at,
            created_at: now,
            last_used_at: None,
            request_count: 0,
            prompt_tokens: 0,
            completion_tokens: 0,
        };
        let pub_json = record.to_public_json();
        self.records.push(record);
        self.save()?;
        Ok((raw_key, pub_json))
    }

    pub fn update(&mut self, body: &Value) -> Result<Value, String> {
        let id = body["id"].as_str().unwrap_or("").trim();
        let Some(rec) = self.records.iter_mut().find(|r| r.id == id) else {
            return Err("API key not found".into());
        };
        if let Some(v) = body.get("enabled").and_then(|x| x.as_bool()) {
            rec.enabled = v;
        }
        if let Some(v) = body.get("allow_llm").and_then(|x| x.as_bool()) {
            rec.allow_llm = v;
        }
        if let Some(v) = body.get("allow_tts").and_then(|x| x.as_bool()) {
            rec.allow_tts = v;
        }
        if let Some(v) = body.get("allow_wake").and_then(|x| x.as_bool()) {
            rec.allow_wake = v;
        }
        if let Some(v) = body.get("allow_external_failover").and_then(|x| x.as_bool()) {
            rec.allow_external_failover = v;
        }
        if let Some(v) = body.get("rate_limit_rpm").and_then(|x| x.as_u64()) {
            rec.rate_limit_rpm = (v as u32).clamp(0, 6000);
        }
        if !rec.allow_llm && !rec.allow_tts {
            return Err("At least one channel (LLM or TTS) must remain enabled".into());
        }
        self.save()?;
        Ok(self.list_public_json())
    }

    pub fn revoke(&mut self, id: &str) -> Result<Value, String> {
        let before = self.records.len();
        let target = id.trim();
        self.records.retain(|r| r.id != target);
        self.windows.remove(target);
        if self.records.len() == before {
            return Err("API key not found".into());
        }
        self.save()?;
        Ok(self.list_public_json())
    }

    pub fn authenticate(&mut self, token: &str, primary_gateway_key: &str, is_tts: bool) -> AuthOutcome {
        let tok = token.trim();
        if tok.is_empty() {
            return AuthOutcome::Unauthorized;
        }
        if constant_time_eq(tok.as_bytes(), primary_gateway_key.as_bytes()) {
            return AuthOutcome::Primary;
        }
        let hash = sha256_hex(tok.as_bytes());
        let now_unix = unix_now();
        let Some(rec) = self
            .records
            .iter()
            .find(|r| constant_time_eq(r.hash_sha256.as_bytes(), hash.as_bytes()))
        else {
            return AuthOutcome::Unauthorized;
        };
        if !rec.enabled {
            return AuthOutcome::Forbidden("API key is paused");
        }
        if rec.expires_at.is_some_and(|exp| now_unix >= exp) {
            return AuthOutcome::Forbidden("API key has expired");
        }
        if is_tts && !rec.allow_tts {
            return AuthOutcome::Forbidden("API key is not authorized for TTS audio");
        }
        if !is_tts && !rec.allow_llm {
            return AuthOutcome::Forbidden("API key is not authorized for LLM text");
        }
        if rec.rate_limit_rpm > 0 {
            let now = Instant::now();
            let win = self.windows.entry(rec.id.clone()).or_default();
            while win.front().is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(60)) {
                win.pop_front();
            }
            if win.len() >= rec.rate_limit_rpm as usize {
                return AuthOutcome::RateLimited;
            }
            win.push_back(now);
        }
        AuthOutcome::AppKey {
            id: rec.id.clone(),
            name: rec.name.clone(),
            allow_wake: rec.allow_wake,
            allow_external_failover: rec.allow_external_failover,
        }
    }

    pub fn record_usage(&mut self, id: &str, prompt_tokens: u64, completion_tokens: u64) {
        if let Some(rec) = self.records.iter_mut().find(|r| r.id == id) {
            rec.request_count = rec.request_count.saturating_add(1);
            rec.prompt_tokens = rec.prompt_tokens.saturating_add(prompt_tokens);
            rec.completion_tokens = rec.completion_tokens.saturating_add(completion_tokens);
            rec.last_used_at = Some(unix_now());
            let _ = self.save();
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Pure-Rust FIPS 180-4 SHA-256 (zero external crate dependencies).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn keystore_enforces_hash_only_storage_scopes_rpm_and_revoke() {
        let dir = std::env::temp_dir().join(format!("koino-keys-{}", random_hex_token(4)));
        let _ = fs::create_dir_all(&dir);
        let mut store = KeyStore::load(&dir);

        let (raw, pub_rec) = store.create("Freefall", true, false, false, false, 2, None).unwrap();
        assert!(raw.starts_with("sk-koino-freefall-"));
        let id = pub_rec["id"].as_str().unwrap().to_string();

        // Raw key is NEVER written to disk; file mode is strictly 0600
        let raw_file = dir.join("secrets/api_keys.json");
        let on_disk = fs::read_to_string(&raw_file).unwrap();
        assert!(!on_disk.contains(&raw));
        let mode = fs::metadata(&raw_file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        // Primary key stays backward compatible
        assert_eq!(store.authenticate("primary-key", "primary-key", true), AuthOutcome::Primary);
        // Scope check: TTS denied
        assert!(matches!(store.authenticate(&raw, "primary-key", true), AuthOutcome::Forbidden(_)));
        // LLM allowed up to RPM=2, 3rd returns RateLimited
        assert!(matches!(store.authenticate(&raw, "primary-key", false), AuthOutcome::AppKey { .. }));
        assert!(matches!(store.authenticate(&raw, "primary-key", false), AuthOutcome::AppKey { .. }));
        assert_eq!(store.authenticate(&raw, "primary-key", false), AuthOutcome::RateLimited);

        // Usage counter updates & persists
        store.record_usage(&id, 120, 45);
        let reloaded = KeyStore::load(&dir);
        let list = reloaded.list_public_json();
        assert_eq!(list["keys"][0]["request_count"], 1);
        assert_eq!(list["keys"][0]["completion_tokens"], 45);
        assert!(list["keys"][0].get("hash_sha256").is_none());

        // Pause -> Forbidden; Revoke -> Unauthorized
        store.update(&json!({"id": id, "enabled": false})).unwrap();
        assert!(matches!(store.authenticate(&raw, "primary-key", false), AuthOutcome::Forbidden(_)));
        store.revoke(&id).unwrap();
        assert_eq!(store.authenticate(&raw, "primary-key", false), AuthOutcome::Unauthorized);

        let _ = fs::remove_dir_all(dir);
    }
}
