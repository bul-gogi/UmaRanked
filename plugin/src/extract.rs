use serde::Serialize;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchSubmission {
    pub schema_version: u32,
    pub plugin_version: String,
    pub captured_at: i64,
    pub race_type: String,
    pub sim_hash: String,
    pub sim_data_base64: String,
    pub race: RaceMetadata,
    pub runners: Vec<RunnerResult>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RaceMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race_track_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub race_instance_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground_type: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground_condition: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub course_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry_num: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RunnerResult {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewer_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trainer_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub horse_index: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame_order: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gate_no: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chara_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chara_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_order: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finish_time_raw: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub running_style: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamina: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub power: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guts: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wiz: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank_score: Option<i64>,
}

pub enum ExtractOutcome {
    Matched(MatchSubmission),
    IgnoredRaceType,
    NotReady,
}

pub fn normalize_field_name(raw: &str) -> String {
    let mut name = raw.trim_start_matches('_');
    if name.is_empty() {
        return String::new();
    }
    if let Some(backing) = name
        .strip_prefix('<')
        .and_then(|s| s.strip_suffix(">k__BackingField"))
    {
        name = backing.trim_start_matches('_');
        if name.is_empty() {
            return String::new();
        }
    }
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    first.to_lowercase().chain(chars).collect()
}

pub fn normalize_field_names(value: &mut Value) {
    match value {
        Value::Array(items) => {
            for item in items {
                normalize_field_names(item);
            }
        }
        Value::Object(map) => {
            let old = std::mem::take(map);
            for (k, mut v) in old {
                normalize_field_names(&mut v);
                map.insert(normalize_field_name(&k), v);
            }
        }
        _ => {}
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn extract_room_match(
    mut raw_race_info: Value,
    captured_at: i64,
    plugin_version: &str,
) -> ExtractOutcome {
    normalize_field_names(&mut raw_race_info);

    let Some(root) = raw_race_info.as_object() else {
        return ExtractOutcome::NotReady;
    };

    let race_type = match root.get("raceType").and_then(Value::as_str) {
        Some(rt) => rt,
        None => return ExtractOutcome::NotReady,
    };

    if race_type != "RoomMatch" {
        return ExtractOutcome::IgnoredRaceType;
    }

    let Some(sim_data) = root
        .get("simDataBase64")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return ExtractOutcome::NotReady;
    };

    let Some(horses) = root.get("raceHorse").and_then(Value::as_array) else {
        return ExtractOutcome::NotReady;
    };
    if horses.is_empty() {
        return ExtractOutcome::NotReady;
    }

    let runners: Vec<RunnerResult> = horses
        .iter()
        .filter_map(Value::as_object)
        .map(extract_runner)
        .collect();

    if runners.is_empty() || !runners.iter().any(|r| r.finish_order.is_some()) {
        return ExtractOutcome::NotReady;
    }

    let sim_hash = sha256_hex(sim_data.as_bytes());
    let race = extract_race_metadata(root, runners.len() as i64);

    ExtractOutcome::Matched(MatchSubmission {
        schema_version: SCHEMA_VERSION,
        plugin_version: plugin_version.to_string(),
        captured_at,
        race_type: "RoomMatch".to_string(),
        sim_hash,
        sim_data_base64: sim_data.to_string(),
        race,
        runners,
    })
}

fn extract_race_metadata(root: &Map<String, Value>, horse_count: i64) -> RaceMetadata {
    RaceMetadata {
        race_id: find_i64(root, &["raceId"]),
        race_track_id: find_i64(root, &["raceTrackId"]),
        race_instance_id: find_i64(root, &["raceInstanceId"]),
        room_id: find_i64(root, &["roomId"]),
        distance: find_i64(root, &["distance"]),
        ground_type: find_non_null(root, &["groundType", "ground"]),
        ground_condition: find_non_null(root, &["groundCondition"]),
        weather: find_non_null(root, &["weather"]),
        season: find_non_null(root, &["season"]),
        turn: find_i64(root, &["turn"]),
        course_id: find_i64(root, &["courseId"]),
        entry_num: find_i64(root, &["entryNum"]).or(Some(horse_count)),
    }
}

fn extract_runner(horse: &Map<String, Value>) -> RunnerResult {
    let trained = horse.get("trainedCharaData").and_then(Value::as_object);
    let chara = horse.get("charaData").and_then(Value::as_object);

    let viewer_id = find_i64(horse, &["viewerId", "ownerViewerId"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["viewerId", "ownerViewerId"])))
        .or_else(|| chara.and_then(|m| find_i64(m, &["viewerId", "ownerViewerId"])));

    let trainer_name = find_str(horse, &["trainerName"])
        .or_else(|| trained.and_then(|m| find_str(m, &["trainerName"])));

    let speed = find_i64(horse, &["speed"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["speed"])));
    let stamina = find_i64(horse, &["stamina"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["stamina"])));
    let power = find_i64(horse, &["power", "pow"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["power", "pow"])));
    let guts = find_i64(horse, &["guts"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["guts"])));
    let wiz = find_i64(horse, &["wiz"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["wiz"])));
    let rank_score = find_i64(horse, &["rankScore"])
        .or_else(|| trained.and_then(|m| find_i64(m, &["rankScore"])));

    RunnerResult {
        viewer_id,
        trainer_name,
        horse_index: find_i64(horse, &["horseIndex"]),
        frame_order: find_i64(horse, &["frameOrder"]),
        gate_no: find_i64(horse, &["gateNo", "gateNumber"]),
        chara_id: find_i64(horse, &["charaId"])
            .or_else(|| trained.and_then(|m| find_i64(m, &["charaId"]))),
        card_id: find_i64(horse, &["cardId"])
            .or_else(|| trained.and_then(|m| find_i64(m, &["cardId"]))),
        chara_name: find_str(horse, &["charaName"]),
        finish_order: find_i64(horse, &["finishOrder"]),
        finish_time_raw: find_f64(horse, &["finishTimeRaw"]),
        running_style: find_non_null(horse, &["runningStyle"]),
        speed,
        stamina,
        power,
        guts,
        wiz,
        rank_score,
    }
}

fn find_i64(map: &Map<String, Value>, keys: &[&str]) -> Option<i64> {
    for key in keys {
        if let Some(val) = map.get(*key) {
            if let Some(n) = val.as_i64() {
                return Some(n);
            }
            if let Some(s) = val.as_str() {
                if let Ok(n) = s.parse::<i64>() {
                    return Some(n);
                }
            }
        }
    }
    None
}

fn find_f64(map: &Map<String, Value>, keys: &[&str]) -> Option<f64> {
    for key in keys {
        if let Some(val) = map.get(*key) {
            if let Some(n) = val.as_f64() {
                return Some(n);
            }
        }
    }
    None
}

fn find_str(map: &Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(s) = map.get(*key).and_then(Value::as_str) {
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

fn find_non_null(map: &Map<String, Value>, keys: &[&str]) -> Option<Value> {
    for key in keys {
        if let Some(val) = map.get(*key) {
            if !val.is_null() {
                return Some(val.clone());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalizes_backing_and_underscore_names() {
        assert_eq!(normalize_field_name("_ownerViewerId"), "ownerViewerId");
        assert_eq!(
            normalize_field_name("<SimDataBase64>k__BackingField"),
            "simDataBase64"
        );
        assert_eq!(
            normalize_field_name("<_viewerId>k__BackingField"),
            "viewerId"
        );
        assert_eq!(normalize_field_name("FinishOrder"), "finishOrder");
        assert_eq!(normalize_field_name(""), "");
    }

    #[test]
    fn ignores_non_room_match_modes() {
        for mode in ["Single", "Champions", "Practice", "TeamStadium"] {
            let input = json!({
                "<RaceType>k__BackingField": mode,
                "<SimDataBase64>k__BackingField": "AAAA",
                "<RaceHorse>k__BackingField": [{ "FinishOrder": 0 }]
            });
            assert!(matches!(
                extract_room_match(input, 1_700_000_000, "0.1.0"),
                ExtractOutcome::IgnoredRaceType
            ));
        }
    }

    #[test]
    fn returns_not_ready_when_sim_or_finish_missing() {
        let missing_sim = json!({
            "RaceType": "RoomMatch",
            "SimDataBase64": "",
            "RaceHorse": [{ "FinishOrder": 0 }]
        });
        assert!(matches!(
            extract_room_match(missing_sim, 1_700_000_000, "0.1.0"),
            ExtractOutcome::NotReady
        ));

        let missing_finish = json!({
            "RaceType": "RoomMatch",
            "SimDataBase64": "AAAA",
            "RaceHorse": [{ "CharaName": "Gold Ship" }]
        });
        assert!(matches!(
            extract_room_match(missing_finish, 1_700_000_000, "0.1.0"),
            ExtractOutcome::NotReady
        ));
    }

    #[test]
    fn extracts_room_match_with_viewer_id_and_sim_hash() {
        let raw = json!({
            "<RaceType>k__BackingField": "RoomMatch",
            "<SimDataBase64>k__BackingField": "SGVsbG8=",
            "<RaceTrackId>k__BackingField": 10006,
            "<Distance>k__BackingField": 2400,
            "<RoomId>k__BackingField": 987654,
            "<RaceHorse>k__BackingField": [
                {
                    "_ownerViewerId": 123456789,
                    "<TrainerName>k__BackingField": "Alice",
                    "<CharaId>k__BackingField": 1007,
                    "<CardId>k__BackingField": 100701,
                    "<CharaName>k__BackingField": "Gold Ship",
                    "<FinishOrder>k__BackingField": 0,
                    "<FinishTimeRaw>k__BackingField": 144.21,
                    "<TrainedCharaData>k__BackingField": {
                        "speed": 1600,
                        "stamina": 1200,
                        "power": 1300,
                        "guts": 900,
                        "wiz": 1100,
                        "rank_score": 25000
                    }
                },
                {
                    "<TrainedCharaData>k__BackingField": {
                        "viewerId": 987654321,
                        "trainerName": "Bob"
                    },
                    "CharaName": "Seiun Sky",
                    "FinishOrder": 1,
                    "FinishTimeRaw": 144.55
                }
            ]
        });

        let ExtractOutcome::Matched(sub) = extract_room_match(raw, 1_700_000_000, "0.1.0") else {
            panic!("expected matched room match");
        };

        assert_eq!(sub.schema_version, 1);
        assert_eq!(sub.race_type, "RoomMatch");
        assert_eq!(sub.sim_data_base64, "SGVsbG8=");
        assert_eq!(sub.sim_hash, sha256_hex(b"SGVsbG8="));
        assert_eq!(sub.race.race_track_id, Some(10006));
        assert_eq!(sub.race.distance, Some(2400));
        assert_eq!(sub.race.room_id, Some(987654));
        assert_eq!(sub.race.entry_num, Some(2));
        assert_eq!(sub.runners.len(), 2);
        assert_eq!(sub.runners[0].viewer_id, Some(123456789));
        assert_eq!(sub.runners[0].trainer_name.as_deref(), Some("Alice"));
        assert_eq!(sub.runners[0].speed, Some(1600));
        assert_eq!(sub.runners[0].finish_order, Some(0));
        assert_eq!(sub.runners[1].viewer_id, Some(987654321));
        assert_eq!(sub.runners[1].trainer_name.as_deref(), Some("Bob"));

        let encoded = serde_json::to_value(&sub).unwrap();
        assert!(encoded.get("race").unwrap().get("turn").is_none());
        assert!(encoded["runners"][1].get("speed").is_none());
    }
}
