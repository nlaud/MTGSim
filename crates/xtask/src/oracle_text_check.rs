//! Finds real Oracle text in tracked files, using the local card database as the reference.
//!
//! Committed tests and fixtures must use invented card text.
//! A long sentence that matches a real card word for word is almost never a coincidence,
//! so any such sentence is a violation.

use aho_corasick::{AhoCorasick, MatchKind};
use rusqlite::{Connection, OpenFlags};
use std::collections::HashSet;
use std::path::Path;

/// Shorter sentences are rules templates that many invented cards share by necessity.
pub const MIN_SENTENCE_CHARS: usize = 45;

/// A search index over every long sentence of real Oracle text.
pub struct OracleIndex {
    matcher: AhoCorasick,
    sentences: Vec<(String, String)>,
}

/// A real sentence found in a file, with the card it comes from.
#[derive(Debug, PartialEq, Eq)]
pub struct OracleMatch<'a> {
    pub card: &'a str,
    pub sentence: &'a str,
}

impl OracleIndex {
    /// Opens the local card database read-only and indexes its Oracle text.
    /// Returns `None` when the database does not exist.
    pub fn load(db_path: &Path) -> anyhow::Result<Option<Self>> {
        if !db_path.exists() {
            return Ok(None);
        }
        let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut stmt = conn.prepare(
            "SELECT name, oracle_text FROM cards UNION SELECT name, oracle_text FROM faces",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut cards = Vec::new();
        for row in rows {
            cards.push(row?);
        }
        Ok(Some(Self::from_cards(
            cards.iter().map(|(n, t)| (n.as_str(), t.as_str())),
        )?))
    }

    /// Builds the index from `(card name, Oracle text)` pairs.
    pub fn from_cards<'a>(cards: impl Iterator<Item = (&'a str, &'a str)>) -> anyhow::Result<Self> {
        let mut seen = HashSet::new();
        let mut sentences = Vec::new();
        for (name, text) in cards {
            for sentence in sentences_of(text) {
                if sentence.chars().count() >= MIN_SENTENCE_CHARS && seen.insert(sentence.clone()) {
                    sentences.push((sentence, name.to_string()));
                }
            }
        }
        let matcher = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .build(sentences.iter().map(|(s, _)| s))?;
        Ok(Self { matcher, sentences })
    }

    /// Returns the first real sentence that the text contains, if any.
    /// Comment markers at the start of a line are skipped, so a sentence that a code comment
    /// wraps over several lines still matches.
    pub fn find<'s>(&'s self, text: &str) -> Option<OracleMatch<'s>> {
        let uncommented: String = text
            .lines()
            .map(|line| line.trim_start().trim_start_matches(['/', '!', '#', '*']))
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        let haystack = normalize(&uncommented);
        self.matcher.find(&haystack).map(|m| {
            let (sentence, card) = &self.sentences[m.pattern().as_usize()];
            OracleMatch { card, sentence }
        })
    }
}

/// Splits Oracle text into normalized sentences, without reminder text.
fn sentences_of(text: &str) -> Vec<String> {
    let mut without_reminders = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => without_reminders.push(c),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for line in without_reminders.lines() {
        let mut current = String::new();
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            current.push(c);
            let ends_sentence = matches!(c, '.' | '!' | '?')
                && chars.peek().is_none_or(|next| next.is_whitespace());
            if ends_sentence {
                out.push(normalize(&current));
                current.clear();
            }
        }
        if !current.trim().is_empty() {
            out.push(normalize(&current));
        }
    }
    out
}

/// Lowercases the text and collapses each run of whitespace to one space.
fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.extend(word.chars().flat_map(char::to_lowercase));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> OracleIndex {
        OracleIndex::from_cards(
            [(
                "Invented Gadget",
                "Flying\nWhen this creature enters, each opponent mills three cards and you scry two. (Reminder text that is ignored by the index.)",
            )]
            .into_iter(),
        )
        .expect("index builds")
    }

    #[test]
    fn finds_a_long_sentence_across_line_breaks_and_case() {
        let idx = index();
        let text =
            "// when THIS creature enters, each opponent mills three\n// cards and you scry two.";
        let found = idx.find(text).expect("match");
        assert_eq!(found.card, "Invented Gadget");
        assert!(found.sentence.starts_with("when this creature enters"));
    }

    #[test]
    fn ignores_short_sentences_reminder_text_and_changed_wording() {
        let idx = index();
        assert_eq!(idx.find("Flying"), None);
        assert_eq!(
            idx.find("Reminder text that is ignored by the index."),
            None
        );
        assert_eq!(
            idx.find("When this creature enters, each opponent mills four cards and you scry two."),
            None
        );
    }
}
