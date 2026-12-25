use crate::config::{api_key, server_url, unix_timestamp};
use crate::extract::{sha256_hex, MatchSubmission};
use crate::log;
use flate2::write::GzEncoder;
use flate2::Compression;
use hmac::{Hmac, Mac};
use std::collections::HashSet;
use std::io::Write;
use std::sync::Mutex;
use std::time::Duration;

type HmacSha256 = Hmac<sha2::Sha256>;

pub const ROOM_MATCH_PATH: &str = "/v1/matches/room";

const DEFAULT_HMAC_KEY_HEX: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";
const HMAC_KEY_HEX: &str = match option_env!("UMARANKED_HMAC_KEY") {
    Some(key) if !key.is_empty() => key,
    _ => DEFAULT_HMAC_KEY_HEX,
};
const HMAC_KEY: [u8; 32] = decode_key(HMAC_KEY_HEX);

static SUBMITTED_HASHES: Mutex<Option<HashSet<String>>> = Mutex::new(None);

const fn hex_nibble(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => panic!("invalid hex character in UMARANKED_HMAC_KEY"),
    }
}

const fn decode_key(s: &str) -> [u8; 32] {
    let bytes = s.as_bytes();
    if bytes.len() != 64 {
        panic!("UMARANKED_HMAC_KEY must be 64 hex characters");
    }
    let mut out = [0u8; 32];
    let mut i = 0;
    while i < 32 {
        out[i] = (hex_nibble(bytes[i * 2]) << 4) | hex_nibble(bytes[i * 2 + 1]);
        i += 1;
    }
    out
}

pub fn is_dev_hmac_key() -> bool {
    HMAC_KEY == [0u8; 32]
}

pub fn generate_nonce() -> Result<String, String> {
    let mut buf = [0u8; 16];
    getrandom::getrandom(&mut buf).map_err(|e| format!("failed to generate nonce: {e}"))?;
    Ok(hex::encode(buf))
}

pub fn build_signing_string(
    method: &str,
    path: &str,
    timestamp: i64,
    nonce: &str,
    body_sha256: &str,
) -> String {
    format!("{method}\n{path}\n{timestamp}\n{nonce}\n{body_sha256}")
}

pub fn sign_request(
    key: &[u8; 32],
    method: &str,
    path: &str,
    timestamp: i64,
    nonce: &str,
    body_sha256: &str,
) -> String {
    let msg = build_signing_string(method, path, timestamp, nonce, body_sha256);
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(msg.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn compress_json(submission: &MatchSubmission) -> Result<Vec<u8>, String> {
    let json = serde_json::to_vec(submission).map_err(|e| format!("serialize failed: {e}"))?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&json)
        .map_err(|e| format!("gzip write failed: {e}"))?;
    encoder
        .finish()
        .map_err(|e| format!("gzip finish failed: {e}"))
}

fn mark_submitted(sim_hash: &str) -> bool {
    let mut guard = SUBMITTED_HASHES.lock().unwrap_or_else(|e| e.into_inner());
    let set = guard.get_or_insert_with(HashSet::new);
    set.insert(sim_hash.to_string())
}

pub fn submit_match(submission: MatchSubmission) {
    let base_url = server_url();
    let key = api_key();
    if base_url.is_empty() || key.is_empty() {
        log!("Skipping upload for {}: serverUrl or apiKey not configured", submission.sim_hash);
        return;
    }

    if !mark_submitted(&submission.sim_hash) {
        return;
    }

    let url = format!("{base_url}{ROOM_MATCH_PATH}");
    let auth = format!("Bearer {key}");
    let sim_hash = submission.sim_hash.clone();

    std::thread::spawn(move || {
        let compressed = match compress_json(&submission) {
            Ok(bytes) => bytes,
            Err(e) => {
                log!("Upload prepare failed for {sim_hash}: {e}");
                return;
            }
        };

        let body_sha256 = sha256_hex(&compressed);
        let timestamp = unix_timestamp();
        let nonce = match generate_nonce() {
            Ok(n) => n,
            Err(e) => {
                log!("Upload nonce failed for {sim_hash}: {e}");
                return;
            }
        };
        let signature = sign_request(&HMAC_KEY, "POST", ROOM_MATCH_PATH, timestamp, &nonce, &body_sha256);

        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .build();

        let send_once = || {
            agent
                .post(&url)
                .set("Authorization", &auth)
                .set("Content-Type", "application/json")
                .set("Content-Encoding", "gzip")
                .set("X-UmaRanked-Version", env!("CARGO_PKG_VERSION"))
                .set("X-UmaRanked-Timestamp", &timestamp.to_string())
                .set("X-UmaRanked-Nonce", &nonce)
                .set("X-UmaRanked-Body-SHA256", &body_sha256)
                .set("X-UmaRanked-Signature", &signature)
                .send_bytes(&compressed)
        };

        match send_once() {
            Ok(resp) => log!("Uploaded {sim_hash} -> HTTP {}", resp.status()),
            Err(ureq::Error::Status(code, _)) if code >= 500 => {
                log!("Server error HTTP {code} for {sim_hash}, retrying once");
                std::thread::sleep(Duration::from_secs(2));
                match send_once() {
                    Ok(resp) => log!("Retry uploaded {sim_hash} -> HTTP {}", resp.status()),
                    Err(e) => log!("Retry failed for {sim_hash}: {e}"),
                }
            }
            Err(ureq::Error::Transport(t)) => {
                log!("Network error for {sim_hash}: {t}, retrying once");
                std::thread::sleep(Duration::from_secs(2));
                match send_once() {
                    Ok(resp) => log!("Retry uploaded {sim_hash} -> HTTP {}", resp.status()),
                    Err(e) => log!("Retry failed for {sim_hash}: {e}"),
                }
            }
            Err(e) => log!("Upload rejected for {sim_hash}: {e}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{RaceMetadata, RunnerResult, SCHEMA_VERSION};
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn canonical_signature_is_deterministic() {
        let key = decode_key("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff");
        let sig1 = sign_request(&key, "POST", ROOM_MATCH_PATH, 1_700_000_000, "abcd", "deadbeef");
        let sig2 = sign_request(&key, "POST", ROOM_MATCH_PATH, 1_700_000_000, "abcd", "deadbeef");
        let sig3 = sign_request(&key, "POST", ROOM_MATCH_PATH, 1_700_000_001, "abcd", "deadbeef");

        assert_eq!(sig1, sig2);
        assert_ne!(sig1, sig3);
        assert_eq!(sig1.len(), 64);
    }

    #[test]
    fn nonce_is_32_hex_chars() {
        let n1 = generate_nonce().unwrap();
        let n2 = generate_nonce().unwrap();
        assert_eq!(n1.len(), 32);
        assert_ne!(n1, n2);
        assert!(n1.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn compress_json_round_trips() {
        let sub = MatchSubmission {
            schema_version: SCHEMA_VERSION,
            plugin_version: "0.1.0".to_string(),
            captured_at: 1_700_000_000,
            race_type: "RoomMatch".to_string(),
            sim_hash: sha256_hex(b"SGVsbG8="),
            sim_data_base64: "SGVsbG8=".to_string(),
            race: RaceMetadata {
                race_track_id: Some(10006),
                ..Default::default()
            },
            runners: vec![RunnerResult {
                viewer_id: Some(42),
                finish_order: Some(0),
                ..Default::default()
            }],
        };

        let gz = compress_json(&sub).unwrap();
        let mut decoded = String::new();
        GzDecoder::new(gz.as_slice()).read_to_string(&mut decoded).unwrap();
        let val: serde_json::Value = serde_json::from_str(&decoded).unwrap();
        assert_eq!(val["raceType"], "RoomMatch");
        assert_eq!(val["runners"][0]["viewerId"], 42);
    }
}
