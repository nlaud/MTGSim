use mtg_core::FormatConfig;

const FIRST_REPLAY_FORMAT_FIELDS: [&str; 4] = [
    "startingLife",
    "startingHandSize",
    "maxHandSize",
    "playerCount",
];

#[test]
fn a_format_config_from_the_first_replay_format_still_loads() {
    let mut old = serde_json::to_value(FormatConfig::default()).expect("serialize config");
    old.as_object_mut()
        .expect("config is a JSON object")
        .retain(|key, _| FIRST_REPLAY_FORMAT_FIELDS.contains(&key.as_str()));

    let loaded: FormatConfig =
        serde_json::from_value(old).expect("every field added later needs a serde default");

    let default = FormatConfig::default();
    assert_eq!(loaded.starting_life, default.starting_life);
    assert_eq!(loaded.starting_hand_size, default.starting_hand_size);
    assert_eq!(loaded.max_hand_size, default.max_hand_size);
    assert_eq!(loaded.player_count, default.player_count);
}
