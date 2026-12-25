# UmaRanked

Hachimi plugin for submitting Umamusume Room Match results to the UmaRanked backend.

`UmaRanked.dll` runs alongside `horseACT.dll` without conflicts. It hooks only `Gallop.RaceInfo.get_SimDataBase64` and `Gallop.RaceInfo.get_RaceTrackId`, uses separate config/log paths, and uploads directly from memory without writing local race JSON files.

## Layout

- `plugin/` - Rust Hachimi plugin (`UmaRanked.dll`)
- `PROTOCOL.md` - HTTP submission, signing, and multi-player consensus spec
- `.github/workflows/release.yml` - Windows release build workflow

## Installation

1. Install [Hachimi Edge](https://github.com/kairusds/Hachimi-Edge/releases/latest).
2. Place `UmaRanked.dll` in the game root directory.
3. Add `"UmaRanked.dll"` to `load_libraries` in `hachimi/config.json` (in any order alongside `horseACT.dll` if you use it):

```json
{
  "load_libraries": [
    "horseACT.dll",
    "UmaRanked.dll"
  ]
}
```

4. Launch the game once to generate `hachimi/umaRankedConfig.json`, then fill in your `apiKey`:

```json
{
  "apiKey": "your-api-key",
  "serverUrl": "https://your-umaranked-server"
}
```

If the DLL was built with `UMARANKED_DEFAULT_SERVER_URL`, `serverUrl` is pre-populated on first launch and can still be overridden locally. Logs are written to `hachimi/umaRanked.log`.

## Building

From the repo root:

```sh
cargo test --manifest-path plugin/Cargo.toml
cargo build --release --manifest-path plugin/Cargo.toml
```

The built plugin is at `plugin/target/release/UmaRanked.dll`.

Optional build-time environment variables (also read from `plugin/.env` or `.env`):

- `UMARANKED_HMAC_KEY` - 64 hex characters (32 bytes) used for `X-UmaRanked-Signature`. Defaults to all zeros in dev builds.
- `UMARANKED_DEFAULT_SERVER_URL` - default base URL written to `umaRankedConfig.json` when empty.

For GitHub Actions releases, set `UMARANKED_HMAC_KEY` as a repository secret and `UMARANKED_DEFAULT_SERVER_URL` as a repository variable, then push a `v*` tag.
