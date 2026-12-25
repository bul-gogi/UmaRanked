# UmaRanked Submission Protocol (v1)

This document defines the wire contract between `UmaRanked.dll` and the UmaRanked backend.

## Endpoint

`POST /v1/matches/room`

The plugin submits gzip-compressed JSON directly from memory when a completed `RoomMatch` is observed.

## Headers

| Header | Value |
| --- | --- |
| `Authorization` | `Bearer <apiKey>` |
| `Content-Type` | `application/json` |
| `Content-Encoding` | `gzip` |
| `X-UmaRanked-Version` | Plugin crate version (e.g. `0.1.0`) |
| `X-UmaRanked-Timestamp` | Unix timestamp in seconds (UTC) |
| `X-UmaRanked-Nonce` | 16 random bytes as 32 lowercase hex chars |
| `X-UmaRanked-Body-SHA256` | Lowercase hex SHA-256 of the raw gzipped request body |
| `X-UmaRanked-Signature` | Lowercase hex HMAC-SHA256 over the canonical signing string |

## Request Signing & Replay Protection

The canonical signing string is newline-delimited (`\n`):

```text
POST
/v1/matches/room
<X-UmaRanked-Timestamp>
<X-UmaRanked-Nonce>
<X-UmaRanked-Body-SHA256>
```

`X-UmaRanked-Signature = hex(HMAC-SHA256(UMARANKED_HMAC_KEY, canonical_string))`

Backend verification steps before parsing JSON:

1. Authenticate `Authorization: Bearer <apiKey>` and resolve the submitting player's linked `viewerId`.
2. Reject requests whose timestamp differs from server time by more than `300` seconds.
3. Atomically check-and-store `(apiKey, nonce)` (or global `nonce`) with a TTL of at least `600` seconds to reject replays.
4. Compute `SHA-256` over the raw gzipped body and compare in constant time with `X-UmaRanked-Body-SHA256`.
5. Recompute `HMAC-SHA256` using `UMARANKED_HMAC_KEY` and compare in constant time with `X-UmaRanked-Signature`.
6. Enforce a bounded decompressed body size before gunzipping to avoid zip bombs.

Note: a client-embedded HMAC key raises the bar against casual forgery, but is not a root of trust on its own. Match integrity relies on server-side simulation validation and multi-player consensus below.

## Payload Schema

After gunzipping:

```json
{
  "schemaVersion": 1,
  "pluginVersion": "0.1.0",
  "capturedAt": 1700000000,
  "raceType": "RoomMatch",
  "simHash": "<sha256 hex of simDataBase64 UTF-8 bytes>",
  "simDataBase64": "<raw base64 simulation data>",
  "race": {
    "raceId": 1234,
    "raceTrackId": 10006,
    "raceInstanceId": 1000601,
    "roomId": 987654,
    "distance": 2400,
    "groundType": "Turf",
    "groundCondition": "Firm",
    "weather": "Sunny",
    "season": "Spring",
    "turn": 1,
    "courseId": 10606,
    "entryNum": 9
  },
  "runners": [
    {
      "viewerId": 123456789,
      "trainerName": "Alice",
      "horseIndex": 0,
      "frameOrder": 1,
      "gateNo": 1,
      "charaId": 1007,
      "cardId": 100701,
      "charaName": "Gold Ship",
      "finishOrder": 0,
      "finishTimeRaw": 144.21,
      "runningStyle": "End",
      "speed": 1600,
      "stamina": 1200,
      "power": 1300,
      "guts": 900,
      "wiz": 1100,
      "rankScore": 25000
    }
  ]
}
```

Optional fields under `race` and each runner are omitted when absent on the reflected object. `finishOrder` is 0-indexed (`0` = 1st place).

## Server-Side Verification & Consensus

1. Recompute `SHA-256(simDataBase64)` and verify it matches `simHash`. Reject on mismatch.
2. Decode/parse `simDataBase64` on the server and cross-check finish order and timings against `runners`. Treat the server-decoded simulation as authoritative over client-reported summary fields.
3. Confirm the submitting account's linked `viewerId` appears in `runners` (or otherwise belongs to the room). Reject unrelated third-party submissions.
4. Group submissions by `simHash` (or `(roomId, raceInstanceId)` to detect conflicts):
   - Single submission: store as `pending` until quorum is met (or flag for review if the room only has one registered player).
   - Multiple players reporting the same `simHash` and matching server-verified results: promote to `verified` once quorum is reached (e.g., `>= 2` distinct registered `viewerId`s in the room).
   - Conflicting `simHash` or runner results for the same room/match: mark as `disputed` and hold rating updates for review.
5. Apply idempotent rating updates keyed by the verified `simHash` so duplicate uploads from the same or additional players never double-count a match.
