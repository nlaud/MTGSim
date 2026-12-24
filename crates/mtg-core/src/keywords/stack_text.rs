pub(crate) fn explained(line: String) -> String {
    if line.contains([':', '.']) {
        return line;
    }
    let words = line.to_lowercase();
    let first = words.split_whitespace().next().unwrap_or_default();
    let meaning = match first {
        "casualty" => "make a copy of the spell.",
        "backup" => {
            "put the +1/+1 counters on the target. Another creature also gains the abilities listed below."
        }
        "training" => "put a +1/+1 counter on this creature.",
        "squad" => "create a copy of this creature for each time the cost was paid.",
        "ravenous" => "draw a card.",
        "increment" => "put a +1/+1 counter on this creature.",
        "offspring" => "create a copy of this creature that is 1/1.",
        "impending" => "remove a time counter from this permanent.",
        "firebending" => "add red mana that lasts until the end of combat.",
        "mobilize" => {
            "create Warriors that are tapped and attacking. They are sacrificed at the end step."
        }
        "station" => {
            "put charge counters on this permanent, as many as the power of the creature that was tapped."
        }
        "saddle" => "this Mount is saddled until the end of the turn.",
        "crew" => "this Vehicle becomes a creature until the end of the turn.",
        "gift" => "the opponent you chose gets it.",
        _ if words.starts_with("job select") => "create a Hero and attach this Equipment to it.",
        _ if words.starts_with("for mirrodin") => "create a Rebel and attach this Equipment to it.",
        _ => return line,
    };
    format!("{line}: {meaning}")
}

#[cfg(test)]
mod tests {
    use super::explained;

    #[test]
    fn a_keyword_alone_says_what_its_trigger_does() {
        assert_eq!(
            explained("Training".to_string()),
            "Training: put a +1/+1 counter on this creature."
        );
        assert_eq!(
            explained("Casualty 2".to_string()),
            "Casualty 2: make a copy of the spell."
        );
    }

    #[test]
    fn a_sentence_and_other_keywords_stay_as_they_are() {
        for text in ["Backup your files.", "Flying", ""] {
            assert_eq!(explained(text.to_string()), text);
        }
    }
}
