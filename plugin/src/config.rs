use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{create_dir_all, read_to_string, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static API_KEY: OnceLock<String> = OnceLock::new();
static SERVER_URL: OnceLock<String> = OnceLock::new();
static LOG_MUTEX: Mutex<()> = Mutex::new(());

fn default_server_url() -> String {
    option_env!("UMARANKED_DEFAULT_SERVER_URL")
        .unwrap_or("")
        .trim()
        .to_string()
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_server_url")]
    pub server_url: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            server_url: default_server_url(),
        }
    }
}

pub fn api_key() -> &'static str {
    API_KEY.get().map(String::as_str).unwrap_or("")
}

pub fn server_url() -> &'static str {
    SERVER_URL.get().map(String::as_str).unwrap_or("")
}

fn hachimi_dir() -> PathBuf {
    let game_dir = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
    game_dir.join("hachimi")
}

pub fn init_config() -> Result<(), String> {
    let dir = hachimi_dir();
    create_dir_all(&dir).map_err(|e| format!("failed to create hachimi dir: {e}"))?;

    let cfg_path = dir.join("umaRankedConfig.json");
    let mut cfg: Config = if cfg_path.exists() {
        read_to_string(&cfg_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    } else {
        Config::default()
    };

    if cfg.server_url.trim().is_empty() {
        cfg.server_url = default_server_url();
    }

    if let Ok(mut file) = File::create(&cfg_path) {
        if let Ok(json) = serde_json::to_string_pretty(&cfg) {
            let _ = writeln!(file, "{json}");
        }
    }

    let _ = API_KEY.set(cfg.api_key.trim().to_string());
    let _ = SERVER_URL.set(cfg.server_url.trim().trim_end_matches('/').to_string());
    Ok(())
}

pub fn unix_timestamp() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn format_utc_timestamp(now: SystemTime) -> String {
    let dur = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let hour = sod / 3600;
    let min = (sod % 3600) / 60;
    let sec = sod % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

pub fn write_log(msg: &str) {
    let _guard = LOG_MUTEX.lock().ok();
    let dir = hachimi_dir();
    let _ = create_dir_all(&dir);
    let log_path = dir.join("umaRanked.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) {
        let ts = format_utc_timestamp(SystemTime::now());
        let _ = writeln!(file, "{ts} [UmaRanked] {msg}");
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {
        $crate::config::write_log(&format!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::{civil_from_days, Config};

    #[test]
    fn config_round_trip() {
        let raw = r#"{"apiKey":"abc123","serverUrl":"https://api.example.com"}"#;
        let cfg: Config = serde_json::from_str(raw).unwrap();
        assert_eq!(cfg.api_key, "abc123");
        assert_eq!(cfg.server_url, "https://api.example.com");

        let encoded = serde_json::to_value(&cfg).unwrap();
        assert_eq!(encoded["apiKey"], "abc123");
        assert_eq!(encoded["serverUrl"], "https://api.example.com");
    }

    #[test]
    fn config_defaults_when_fields_missing() {
        let cfg: Config = serde_json::from_str("{}").unwrap();
        assert_eq!(cfg.api_key, "");
        assert_eq!(cfg.server_url, super::default_server_url());
    }

    #[test]
    fn civil_date_matches_epoch() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(20_813), (2026, 12, 26));
    }
}
