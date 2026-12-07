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

    // Self tokens to replace
    let mut self_phrases = vec![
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
    ];

    let trimmed_name = card_name.trim();
    if !trimmed_name.is_empty() {
        self_phrases.push(trimmed_name.to_string());
        // For legendary cards, e.g. "Thalia, Guardian of Thraben", card text often refers to "Thalia"
        if let Some((first, _)) = trimmed_name.split_once(',') {
            let first_trimmed = first.trim();
            if first_trimmed.len() >= 3 && !first_trimmed.contains(' ') {
                self_phrases.push(first_trimmed.to_string());
            }
        }
    }

    // Sort by length descending so longer phrases match first
    self_phrases.sort_by_key(|b| std::cmp::Reverse(b.len()));

    for phrase in self_phrases {
        result = replace_case_insensitive_word(&result, &phrase, "~");
    }

    result
}

/// Case-insensitive whole-phrase replacement.
fn replace_case_insensitive_word(text: &str, pattern: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = 0;
    let text_lower = text.to_lowercase();
    let pat_lower = pattern.to_lowercase();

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

        if left_ok && right_ok {
            out.push_str(&text[start..abs_idx]);
            out.push_str(replacement);
            start = end_idx;
        } else {
            out.push_str(&text[start..end_idx]);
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
}
