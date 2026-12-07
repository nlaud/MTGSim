//! Stickers (rule 123).

use crate::keyword::KeywordId;
use serde::{Deserialize, Serialize};

/// What a sticker does (rules 123.6 to 123.9).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum StickerKind {
    /// A word added to the name of the object (rule 123.6).
    Name(String),
    /// An ability the object gains (rule 123.7). Only keyword abilities are modeled.
    Ability(KeywordId),
    /// Sets the power and toughness of a creature (rule 123.8).
    PowerToughness(i32, i32),
    /// A marker with no effect on the game (rule 123.9).
    Art(String),
}

/// One sticker a player has access to. Each is distinct from every other, even with the same
/// text (rule 123.3a), so each has its own number.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StickerDef {
    pub id: u32,
    pub kind: StickerKind,
    /// The number of ticket counters the owner pays to put it on an object (rule 123.3c).
    pub ticket_cost: u32,
}

impl StickerDef {
    /// Reads a sticker from the short text a scenario or a sticker sheet gives: "name Dark",
    /// "ability flying", "pt 4/4" or "art Moon", with " tk2" at the end for a ticket cost.
    pub fn parse(id: u32, text: &str) -> Option<Self> {
        let mut words: Vec<&str> = text.split_whitespace().collect();
        let mut ticket_cost = 0;
        if let Some(cost) = words
            .last()
            .and_then(|w| w.strip_prefix("tk"))
            .and_then(|n| n.parse::<u32>().ok())
        {
            ticket_cost = cost;
            words.pop();
        }
        let (&class, rest) = words.split_first()?;
        let rest = rest.join(" ");
        let kind = match class {
            "name" if !rest.is_empty() => StickerKind::Name(rest),
            "art" if !rest.is_empty() => StickerKind::Art(rest),
            "ability" => StickerKind::Ability(KeywordId::from_name(&rest)?),
            "pt" => {
                let (p, t) = rest.split_once('/')?;
                StickerKind::PowerToughness(p.trim().parse().ok()?, t.trim().parse().ok()?)
            }
            _ => return None,
        };
        Some(Self {
            id,
            kind,
            ticket_cost,
        })
    }

    /// A short label for the table, such as "Name: Dark" or "4/4".
    pub fn label(&self) -> String {
        match &self.kind {
            StickerKind::Name(word) => format!("Name: {word}"),
            StickerKind::Ability(kw) => format!("Ability: {}", kw.name()),
            StickerKind::PowerToughness(p, t) => format!("{p}/{t}"),
            StickerKind::Art(art) => format!("Art: {art}"),
        }
    }
}

/// The kind of sticker an effect puts on an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum StickerClass {
    Any,
    Name,
    Ability,
    PowerToughness,
    Art,
}

impl StickerClass {
    pub fn fits(self, kind: &StickerKind) -> bool {
        matches!(
            (self, kind),
            (Self::Any, _)
                | (Self::Name, StickerKind::Name(_))
                | (Self::Ability, StickerKind::Ability(_))
                | (Self::PowerToughness, StickerKind::PowerToughness(..))
                | (Self::Art, StickerKind::Art(_))
        )
    }
}

/// A number read from a sticker (rules 123.6d, 123.6e and 123.8a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum StickerStat {
    /// The number of different vowels (A, E, I, O, U and Y) on the sticker that was just placed.
    UniqueVowels,
    /// The number of letters on the sticker that was just placed.
    Letters,
    /// The total printed power of the power and toughness stickers on permanents you control.
    TotalPower,
    /// The total printed toughness of the power and toughness stickers on permanents you control.
    TotalToughness,
}

/// How many different vowels a word has; case does not matter (rule 123.6e).
pub fn unique_vowels(word: &str) -> usize {
    let mut seen = Vec::new();
    for c in word.chars().flat_map(char::to_lowercase) {
        if "aeiouy".contains(c) && !seen.contains(&c) {
            seen.push(c);
        }
    }
    seen.len()
}

/// How many letters a word has (rule 123.6d).
pub fn letter_count(word: &str) -> usize {
    word.chars().filter(|c| c.is_alphabetic()).count()
}

/// The sticker sheet the table gives every player of a game started from decks: the text of
/// each sticker, as `StickerDef::parse` reads it.
pub const DEFAULT_STICKER_SHEET: &[&str] = &[
    "name Mighty",
    "name Ancient",
    "name Golden",
    "ability flying",
    "ability vigilance",
    "ability lifelink",
    "pt 4/4",
    "pt 1/6",
    "pt 6/6 tk2",
    "art Moon",
];
