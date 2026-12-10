//! Text normalization: strips reminder text, replaces self-references, and unifies punctuation.

/// Replaces card name, "this spell", "this artifact", "this creature", "this permanent",
/// "this card", etc. with a single self token `~`.
pub fn normalize_oracle_text(text: &str, card_name: &str) -> String {
    let mut normalized = String::with_capacity(text.len());

    // 1. Strip reminder text in parentheses: (...)
    let mut in_paren = false;
    for ch in text.chars() {
        if ch == '(' {
            in_paren = true;
        } else if ch == ')' {
            in_paren = false;
            normalized.push(' ');
        } else if !in_paren {
            // Normalize unicode quotes and dashes
            match ch {
                '’' | '‘' | '`' => normalized.push('\''),
                '\u{2014}' | '\u{2013}' | '\u{2015}' | '\u{2212}' => normalized.push('-'),
                '“' | '”' => normalized.push('"'),
                _ => normalized.push(ch),
            }
        }
    }

    // 2. Replace self references: card name and "this <type>"
    let mut result = normalized;

    let mut card_phrases = Vec::new();
    let trimmed_name = card_name.trim();
    if !trimmed_name.is_empty() {
        card_phrases.push(trimmed_name.to_string());
        // Legendary cards often refer to themselves by the shortened name before a comma
        // (rule 201.5c), e.g. "Test Vora, the Bold" -> "Test Vora".
        if let Some((first, _)) = trimmed_name.split_once(',') {
            let first_trimmed = first.trim();
            if first_trimmed.len() >= 3
                && !matches!(
                    first_trimmed.to_ascii_lowercase().as_str(),
                    "the" | "and" | "for" | "you" | "all" | "any" | "one" | "two" | "its"
                )
            {
                card_phrases.push(first_trimmed.to_string());
            }
        }
    }
    card_phrases.sort_by_key(|b| std::cmp::Reverse(b.len()));

    // Inside a quoted granted ability, the granting card's name means the granter itself
    // (rule 201.5a), while "this <type>" or "~" means the object that received the ability
    // (rule 201.5b).
    for phrase in card_phrases {
        let shortened = phrase != trimmed_name;
        result = replace_case_insensitive_quoted(&result, &phrase, "~", "~granter", shortened);
    }

    let mut this_phrases = vec![
        "this spell".to_string(),
        "this permanent".to_string(),
        "this creature".to_string(),
        "this artifact".to_string(),
        "this enchantment".to_string(),
        "this land".to_string(),
        "this card".to_string(),
        "this token".to_string(),
        "this plane".to_string(),
        "this aura".to_string(),
        "this equipment".to_string(),
        "this vehicle".to_string(),
        "this battle".to_string(),
        "this class".to_string(),
        "this saga".to_string(),
        "this siege".to_string(),
        "this spacecraft".to_string(),
        "this mount".to_string(),
        "this case".to_string(),
        "this attraction".to_string(),
        "this planet".to_string(),
        "this room".to_string(),
    ];
    this_phrases.sort_by_key(|b| std::cmp::Reverse(b.len()));

    for phrase in this_phrases {
        result = replace_case_insensitive_quoted(&result, &phrase, "~", "~", false);
    }

    result
}

/// Case-insensitive whole-phrase replacement with distinct replacements outside and inside quotes.
fn replace_case_insensitive_quoted(
    text: &str,
    pattern: &str,
    outside_replacement: &str,
    inside_replacement: &str,
    shortened_name: bool,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    let text_lower = text.to_lowercase();
    let pat_lower = pattern.to_lowercase();
    let mut in_quotes = false;

    let advance_quotes = |slice: &str, state: &mut bool| {
        for ch in slice.chars() {
            if ch == '"' {
                *state = !*state;
            } else if ch == '\n' {
                *state = false;
            }
        }
    };

    while let Some(idx) = text_lower[start..].find(&pat_lower) {
        let abs_idx = start + idx;
        let end_idx = abs_idx + pattern.len();

        // Check word boundaries if pattern starts/ends with alphanumeric
        let left_ok = if abs_idx == 0 {
            true
        } else {
            let prev = text[..abs_idx].chars().next_back().unwrap();
            !prev.is_alphanumeric()
        };

        let right_ok = if end_idx >= text.len() {
            true
        } else {
            let next = text[end_idx..].chars().next().unwrap();
            !next.is_alphanumeric()
        };

        // A shortened name after "each" or an article names a type that the card shares, such
        // as a planeswalker type, and not the card (rule 201.5c).
        let names_a_type = shortened_name
            && ["each ", "a ", "an ", "another "].iter().any(|word| {
                text_lower[..abs_idx]
                    .strip_suffix(word)
                    .is_some_and(|before| !before.ends_with(char::is_alphanumeric))
            });

        advance_quotes(&text[start..abs_idx], &mut in_quotes);
        if left_ok && right_ok && !names_a_type {
            out.push_str(&text[start..abs_idx]);
            // "named <name>" is about the name itself (rule 201.2), not about one object.
            out.push_str(if in_quotes && !text_lower[..abs_idx].ends_with("named ") {
                inside_replacement
            } else {
                outside_replacement
            });
            advance_quotes(&text[abs_idx..end_idx], &mut in_quotes);
            start = end_idx;
        } else {
            out.push_str(&text[start..end_idx]);
            advance_quotes(&text[abs_idx..end_idx], &mut in_quotes);
            start = end_idx;
        }
    }

    out.push_str(&text[start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_reminder_and_self() {
        let text = "Sacrifice this artifact (It's an artifact): Add one mana of any color.";
        let norm = normalize_oracle_text(text, "Test Petal");
        assert!(norm.contains("Sacrifice ~"));
        assert!(!norm.contains("artifact)"));
    }

    #[test]
    fn test_normalize_card_name() {
        let text = "When Synthetic Petal enters, sacrifice Synthetic Petal.";
        let norm = normalize_oracle_text(text, "Synthetic Petal");
        assert_eq!(norm, "When ~ enters, sacrifice ~.");
    }

    #[test]
    fn test_normalize_shortened_legend_name() {
        let text = "When Test Vora enters, put a +1/+1 counter on Test Vora.";
        let norm = normalize_oracle_text(text, "Test Vora, the Bold");
        assert_eq!(norm, "When ~ enters, put a +1/+1 counter on ~.");
    }

    #[test]
    fn test_normalize_name_after_named_stays_a_name() {
        let text = "Creatures have \"{T}: Count the permanents named Test Relic.\"";
        let norm = normalize_oracle_text(text, "Test Relic");
        assert_eq!(
            norm,
            "Creatures have \"{T}: Count the permanents named ~.\""
        );
    }

    #[test]
    fn test_normalize_shortened_name_used_as_a_type() {
        let text = "Test Vora enters. Put a counter on each Test Vora you control.";
        let norm = normalize_oracle_text(text, "Test Vora, the Bold");
        assert_eq!(
            norm,
            "~ enters. Put a counter on each Test Vora you control."
        );
    }

    #[test]
    fn test_normalize_granter_name_inside_quotes() {
        let text = "Equipped creature has \"{T}: Put a +1/+1 counter on this creature and a +1/+1 counter on Test Relic.\"";
        let norm = normalize_oracle_text(text, "Test Relic");
        assert_eq!(
            norm,
            "Equipped creature has \"{T}: Put a +1/+1 counter on ~ and a +1/+1 counter on ~granter.\""
        );
    }
}
