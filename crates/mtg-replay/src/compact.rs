use mtg_core::{Decision, FormatConfig, ReplayFile};
use serde::de::{self, Deserializer};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

/// A compact decision representation where consecutive PassPriority decisions are run-length encoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompactDecision {
    PassPriority(u32),
    Decision(Decision),
}

impl Serialize for CompactDecision {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match self {
            CompactDecision::PassPriority(count) => {
                let mut map = serializer.serialize_map(Some(2))?;
                map.serialize_entry("action", "passPriority")?;
                map.serialize_entry("count", count)?;
                map.end()
            }
            CompactDecision::Decision(d) => d.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for CompactDecision {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let val = serde_json::Value::deserialize(deserializer)?;
        match &val {
            serde_json::Value::Number(n) => {
                if let Some(count) = n.as_u64() {
                    Ok(CompactDecision::PassPriority(count as u32))
                } else {
                    Err(de::Error::custom("invalid number for pass priority count"))
                }
            }
            serde_json::Value::Object(map) => {
                if let Some(count) = map.get("passPriority").and_then(|c| c.as_u64()) {
                    return Ok(CompactDecision::PassPriority(count as u32));
                }
                let is_pass = map
                    .get("action")
                    .or_else(|| map.get("type"))
                    .and_then(|t| t.as_str())
                    == Some("passPriority");
                if is_pass {
                    let count = map.get("count").and_then(|c| c.as_u64()).unwrap_or(1) as u32;
                    return Ok(CompactDecision::PassPriority(count));
                }
                let decision: Decision = serde_json::from_value(val).map_err(de::Error::custom)?;
                Ok(CompactDecision::Decision(decision))
            }
            _ => {
                let decision: Decision = serde_json::from_value(val).map_err(de::Error::custom)?;
                Ok(CompactDecision::Decision(decision))
            }
        }
    }
}

/// Compresses a slice of decisions by grouping consecutive PassPriority decisions into counts.
pub fn compress_decisions(decisions: &[Decision]) -> Vec<CompactDecision> {
    let mut compact = Vec::new();
    let mut pass_count = 0u32;
    for d in decisions {
        if matches!(d, Decision::PassPriority) {
            pass_count += 1;
        } else {
            if pass_count > 0 {
                compact.push(CompactDecision::PassPriority(pass_count));
                pass_count = 0;
            }
            compact.push(CompactDecision::Decision(d.clone()));
        }
    }
    if pass_count > 0 {
        compact.push(CompactDecision::PassPriority(pass_count));
    }
    compact
}

/// Expands compact decisions back into standard decisions.
pub fn expand_decisions(compact: &[CompactDecision]) -> Vec<Decision> {
    let mut decisions = Vec::new();
    for item in compact {
        match item {
            CompactDecision::PassPriority(count) => {
                for _ in 0..*count {
                    decisions.push(Decision::PassPriority);
                }
            }
            CompactDecision::Decision(d) => {
                decisions.push(d.clone());
            }
        }
    }
    decisions
}

/// Compact representation of a complete ReplayFile for .mtgr storage.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactReplayFile {
    pub format_version: u32,
    pub engine_version: String,
    pub config: FormatConfig,
    pub decks: Vec<Vec<String>>,
    #[serde(default)]
    pub commanders: Vec<Vec<String>>,
    #[serde(default)]
    pub companions: Vec<Option<String>>,
    #[serde(default)]
    pub sideboards: Vec<Vec<String>>,
    #[serde(default)]
    pub stickers: Vec<Vec<String>>,
    #[serde(default)]
    pub circles: Vec<Vec<(String, String)>>,
    #[serde(default)]
    pub commander_colors: Vec<Vec<Option<mtg_ir::mana::Color>>>,
    pub seed: u64,
    pub decisions: Vec<CompactDecision>,
}

impl CompactReplayFile {
    pub fn from_replay_file(file: &ReplayFile) -> Self {
        Self {
            format_version: file.format_version,
            engine_version: file.engine_version.clone(),
            config: file.config.clone(),
            decks: file.decks.clone(),
            commanders: file.commanders.clone(),
            companions: file.companions.clone(),
            sideboards: file.sideboards.clone(),
            stickers: file.stickers.clone(),
            circles: file.circles.clone(),
            commander_colors: file.commander_colors.clone(),
            seed: file.seed,
            decisions: compress_decisions(&file.decisions),
        }
    }

    pub fn to_replay_file(&self) -> ReplayFile {
        ReplayFile {
            format_version: self.format_version,
            engine_version: self.engine_version.clone(),
            config: self.config.clone(),
            decks: self.decks.clone(),
            commanders: self.commanders.clone(),
            companions: self.companions.clone(),
            sideboards: self.sideboards.clone(),
            stickers: self.stickers.clone(),
            circles: self.circles.clone(),
            commander_colors: self.commander_colors.clone(),
            seed: self.seed,
            decisions: expand_decisions(&self.decisions),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_answers_keep_their_place_in_the_compact_form() {
        let decisions = vec![
            Decision::PassPriority,
            Decision::RepeatRecorded {
                times: "1000000".parse().unwrap(),
            },
            Decision::AcceptShortcut,
            Decision::ShortenShortcut { times: 3u64.into() },
            Decision::PassPriority,
        ];
        let compact = compress_decisions(&decisions);
        assert_eq!(compact.len(), 5);
        assert_eq!(expand_decisions(&compact), decisions);
        let json = serde_json::to_string(&compact).unwrap();
        let back: Vec<CompactDecision> = serde_json::from_str(&json).unwrap();
        assert_eq!(expand_decisions(&back), decisions);
    }

    #[test]
    fn test_compact_decision_json_representations() {
        // {"action":"passPriority","count":5}
        let json1 = r#"{"action":"passPriority","count":5}"#;
        let d1: CompactDecision = serde_json::from_str(json1).expect("parse json1");
        assert_eq!(d1, CompactDecision::PassPriority(5));

        // {"type":"passPriority","count":5}
        let json1b = r#"{"type":"passPriority","count":5}"#;
        let d1b: CompactDecision = serde_json::from_str(json1b).expect("parse json1b");
        assert_eq!(d1b, CompactDecision::PassPriority(5));

        // {"passPriority":3}
        let json2 = r#"{"passPriority":3}"#;
        let d2: CompactDecision = serde_json::from_str(json2).expect("parse json2");
        assert_eq!(d2, CompactDecision::PassPriority(3));

        // integer count
        let json3 = "7";
        let d3: CompactDecision = serde_json::from_str(json3).expect("parse json3");
        assert_eq!(d3, CompactDecision::PassPriority(7));

        // {"action":"passPriority"} defaults to count 1
        let json4 = r#"{"action":"passPriority"}"#;
        let d4: CompactDecision = serde_json::from_str(json4).expect("parse json4");
        assert_eq!(d4, CompactDecision::PassPriority(1));

        // Keep
        let json5 = r#"{"action":"keep"}"#;
        let d5: CompactDecision = serde_json::from_str(json5).expect("parse json5");
        assert_eq!(d5, CompactDecision::Decision(Decision::Keep));
    }

    #[test]
    fn test_compress_expand_decisions() {
        let decisions = vec![
            Decision::Keep,
            Decision::PassPriority,
            Decision::PassPriority,
            Decision::PassPriority,
            Decision::PlayLand {
                group_id: mtg_core::GroupId(1),
            },
            Decision::PassPriority,
            Decision::PassPriority,
        ];

        let compact = compress_decisions(&decisions);
        assert_eq!(compact.len(), 4);
        assert_eq!(compact[0], CompactDecision::Decision(Decision::Keep));
        assert_eq!(compact[1], CompactDecision::PassPriority(3));
        assert_eq!(
            compact[2],
            CompactDecision::Decision(Decision::PlayLand {
                group_id: mtg_core::GroupId(1),
            })
        );
        assert_eq!(compact[3], CompactDecision::PassPriority(2));

        let expanded = expand_decisions(&compact);
        assert_eq!(decisions, expanded);
    }
}
