use mtg_core::{CardDef, Rng};
use mtg_ir::card_face::CardFace;
use std::collections::{BTreeMap, BTreeSet};

const SHARED_MECHANICS: &[&str] = &[
    "attack",
    "block",
    "copy",
    "counter",
    "damage",
    "discard",
    "draw",
    "exile",
    "face down",
    "graveyard",
    "library",
    "life",
    "mana",
    "phase",
    "sacrifice",
    "tap",
    "token",
    "transform",
    "untap",
];

const LONGEST_NAME_IN_WORDS: usize = 3;

pub struct SmokeGroups {
    traits_of: Vec<Vec<String>>,
    names_in: Vec<Vec<String>>,
    cards_with: BTreeMap<String, Vec<usize>>,
    cards_naming: BTreeMap<String, Vec<usize>>,
}

impl SmokeGroups {
    pub fn new(cards: &[CardDef]) -> Self {
        let own_traits: Vec<BTreeSet<String>> = cards.iter().map(card_traits).collect();
        let mut vocabulary: BTreeSet<&str> = own_traits.iter().flatten().map(|t| &**t).collect();
        vocabulary.extend(SHARED_MECHANICS);

        let mut groups = Self {
            traits_of: Vec::new(),
            names_in: Vec::new(),
            cards_with: BTreeMap::new(),
            cards_naming: BTreeMap::new(),
        };
        for (index, card) in cards.iter().enumerate() {
            let names = names_in_text(card, &vocabulary);
            let mut traits = own_traits[index].clone();
            traits.extend(
                names
                    .iter()
                    .filter(|name| SHARED_MECHANICS.contains(&name.as_str()))
                    .cloned(),
            );
            for name in &names {
                groups
                    .cards_naming
                    .entry(name.clone())
                    .or_default()
                    .push(index);
            }
            for card_trait in &traits {
                groups
                    .cards_with
                    .entry(card_trait.clone())
                    .or_default()
                    .push(index);
            }
            groups.traits_of.push(traits.into_iter().collect());
            groups.names_in.push(names.into_iter().collect());
        }
        groups
    }

    pub fn group(&self, seed: u64) -> Vec<usize> {
        let mut rng = Rng::seed_from_u64(seed);
        let count = self.traits_of.len();
        let size = (2 + below(&mut rng, 2)).min(count);
        let mut group = vec![below(&mut rng, count)];
        while group.len() < size {
            let member = group[below(&mut rng, group.len())];
            let partner = self
                .touching(member, &mut rng)
                .filter(|partner| !group.contains(partner))
                .unwrap_or_else(|| {
                    let start = below(&mut rng, count);
                    (start..count)
                        .chain(0..start)
                        .find(|index| !group.contains(index))
                        .expect("the group is smaller than the card list")
                });
            group.push(partner);
        }
        group
    }

    fn touching(&self, card: usize, rng: &mut Rng) -> Option<usize> {
        let (words, partners) = if below(rng, 2) == 0 {
            (&self.names_in[card], &self.cards_with)
        } else {
            (&self.traits_of[card], &self.cards_naming)
        };
        let partners = partners.get(pick(words, rng)?)?;
        pick(partners, rng).copied()
    }
}

fn below(rng: &mut Rng, count: usize) -> usize {
    rng.next_bounded(count as u64) as usize
}

fn pick<'a, T>(items: &'a [T], rng: &mut Rng) -> Option<&'a T> {
    (!items.is_empty()).then(|| &items[below(rng, items.len())])
}

fn faces(card: &CardDef) -> impl Iterator<Item = &CardFace> {
    std::iter::once(&card.face).chain(&card.faces)
}

fn card_traits(card: &CardDef) -> BTreeSet<String> {
    faces(card)
        .flat_map(|face| {
            let types = face
                .card_types
                .iter()
                .map(|t| spaced_words(&format!("{t:?}")));
            let supertypes = face
                .supertypes
                .iter()
                .map(|t| spaced_words(&format!("{t:?}")));
            let subtypes = face.subtypes.iter().map(|t| t.to_lowercase());
            let keywords = face
                .keywords
                .iter()
                .map(|k| spaced_words(&format!("{k:?}")));
            types
                .chain(supertypes)
                .chain(subtypes)
                .chain(keywords)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn spaced_words(camel_case: &str) -> String {
    let mut words = String::new();
    for c in camel_case.chars() {
        if c.is_uppercase() && !words.is_empty() {
            words.push(' ');
        }
        words.extend(c.to_lowercase());
    }
    words
}

fn names_in_text(card: &CardDef, vocabulary: &BTreeSet<&str>) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for text in faces(card).flat_map(|face| &face.ability_texts) {
        let text = text.to_lowercase();
        let words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .filter(|word| !word.is_empty())
            .collect();
        for length in 1..=LONGEST_NAME_IN_WORDS {
            for run in words.windows(length) {
                let phrase = run.join(" ");
                let singular = phrase.strip_suffix('s').unwrap_or(&phrase);
                names.extend(
                    [phrase.as_str(), singular]
                        .into_iter()
                        .filter(|name| vocabulary.contains(name))
                        .map(str::to_string),
                );
            }
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, type_line: &str, text: &str) -> CardDef {
        mtg_text::registry::register_type_line(type_line);
        let creature = type_line.contains("Creature").then_some("2");
        let face = mtg_text::parse_card(
            name,
            Some("{2}"),
            type_line,
            Some(text),
            creature,
            creature,
            None,
            None,
        )
        .unwrap_or_else(|e| panic!("parse {name}: {e:?}"));
        CardDef::from_face(name, face)
    }

    #[test]
    fn a_group_repeats_and_joins_a_card_with_one_that_names_what_it_has() {
        let cards = [
            card("Test Griffin", "Creature - Griffin", "Flying"),
            card("Test Lizard", "Creature - Lizard", "Trample"),
            card(
                "Test Griffin Banner",
                "Artifact",
                "Griffins you control get +1/+1.",
            ),
        ];
        let groups = SmokeGroups::new(&cards);
        assert_eq!(groups.names_in[2], ["griffin"]);
        assert_eq!(groups.cards_with["griffin"], [0]);

        for seed in 0..50 {
            let group = groups.group(seed);
            assert_eq!(group, groups.group(seed));
            let different: BTreeSet<_> = group.iter().collect();
            assert_eq!(different.len(), group.len());
            assert!((2..=3).contains(&group.len()));
        }
    }
}
