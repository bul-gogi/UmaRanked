use std::env;
use std::fs;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=.env");
    println!("cargo:rerun-if-changed=../.env");
    println!("cargo:rerun-if-env-changed=UMARANKED_HMAC_KEY");
    println!("cargo:rerun-if-env-changed=UMARANKED_DEFAULT_SERVER_URL");

    let keys = ["UMARANKED_HMAC_KEY", "UMARANKED_DEFAULT_SERVER_URL"];
    let env_paths = [Path::new(".env"), Path::new("../.env")];

    for path in env_paths {
        let Ok(contents) = fs::read_to_string(path) else {
            continue;
        };
        for line in contents.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            if !keys.contains(&key) {
                continue;
            }
            if env::var_os(key).is_some() {
                continue;
            }
            let val = val.trim().trim_matches('"').trim_matches('\'');
            println!("cargo:rustc-env={key}={val}");
        }
    }
}
