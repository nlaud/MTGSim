//! The rules text of spells and abilities, for the questions that name them: a question such
//! as a request for targets shows the text of the spell or ability that asks, and the order of
//! triggers shows the text of each trigger.

use crate::catalog::CardDef;
use crate::game::Game;
use crate::object::{ObjectKind, ObjectState};
use crate::view::AbilityText;
use crate::zone::ObjectSnapshot;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;

/// The spell or ability that asks a question, such as for targets: the name of the spell or of
/// the source of the ability, and its rules text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asker {
    pub source_name: String,
    pub text: String,
}

impl Game {
    /// The line of rules text that `wanted` came from: in the text of `source` first, then in
    /// the text of every other card in play or in a public zone. An ability that an Aura or an
    /// Equipment grants is in that permanent's text, and a delayed trigger is in the text of the
    /// spell or ability that created it.
    pub(crate) fn ability_rules_text(
        &self,
        source: Option<CardDef>,
        wanted: &Ability,
    ) -> Option<String> {
        // A merged permanent has the abilities of each of its cards (rule 731.2b).
        let others = self
            .battlefield
            .groups
            .iter()
            .chain(self.stack.runs.iter())
            .chain(self.exile.groups.iter())
            .chain(self.players.iter().flat_map(|p| p.graveyard.runs.iter()))
            .flat_map(|g| {
                std::iter::once(&g.state.kind).chain(g.state.merged.iter().map(|part| &part.kind))
            })
            .filter_map(|kind| self.get_card_def(kind));
        let nested = match wanted {
            Ability::Triggered(t) => serde_json::to_string(t),
            other => serde_json::to_string(other),
        }
        .unwrap_or_default();
        for def in source.into_iter().chain(others) {
            for face in &def.faces {
                for (ability, text) in face.abilities.iter().zip(&face.ability_texts) {
                    if text.is_empty() {
                        continue;
                    }
                    // A granted ability names the card that grants it (rule 201.5a): that is the
                    // card whose text this is, while "~" means the object that has the ability.
                    let named = |line: &str| line.replace("~granter", &face.name);
                    if ability == wanted {
                        return Some(named(text));
                    }
                    let holds_it = !nested.is_empty()
                        && serde_json::to_string(ability).is_ok_and(|json| json.contains(&nested));
                    if holds_it && let Some(part) = held_ability_text(text) {
                        return Some(named(&part));
                    }
                }
            }
        }
        None
    }

    /// What each activated ability of a permanent, and of a card in a graveyard that works from
    /// there, says. An ability that no card in a public zone prints has no text here, such as the
    /// mana ability of a basic land type.
    pub fn ability_texts(&self) -> Vec<AbilityText> {
        let mut texts = Vec::new();
        for group in &self.battlefield.groups {
            // A face-down permanent has none of the abilities of its card (rule 708.2a).
            let def = (!group.state.face_down)
                .then(|| self.get_card_def(&group.state.kind))
                .flatten();
            for (ability_index, ability) in self.abilities_in_play(group).iter().enumerate() {
                let Ability::Activated {
                    is_mana_ability, ..
                } = ability
                else {
                    continue;
                };
                let text = match def.as_ref().and_then(|d| printed_text(d, ability)) {
                    Some(text) => text,
                    None if *is_mana_ability => describe_ability(ability),
                    None => self
                        .ability_rules_text(None, ability)
                        .unwrap_or_else(|| describe_ability(ability)),
                };
                texts.push(AbilityText {
                    group_id: group.id,
                    ability_index,
                    text,
                });
            }
        }
        for group in self.players.iter().flat_map(|p| &p.graveyard.runs) {
            let Some(def) = self.get_card_def(&group.state.kind) else {
                continue;
            };
            let face = def.active_face(&group.state);
            for (ability_index, (ability, text)) in
                face.abilities.iter().zip(&face.ability_texts).enumerate()
            {
                if matches!(ability, Ability::Activated { costs, .. }
                    if costs.contains(&Cost::ExileSelfFromGraveyard))
                    && !text.is_empty()
                {
                    texts.push(AbilityText {
                        group_id: group.id,
                        ability_index,
                        text: text.clone(),
                    });
                }
            }
        }
        texts
    }

    /// The card a snapshot of a permanent is, for the text of its abilities.
    fn snapshot_def(
        &self,
        snapshot: Option<&ObjectSnapshot>,
        card_id: Option<&str>,
    ) -> Option<CardDef> {
        snapshot
            .and_then(|snap| self.get_card_def(&snap.state.kind))
            .or_else(|| card_id.and_then(|id| self.catalog.get(id)))
    }

    /// The name and art the source of an ability on the stack shows: as it is now while it is
    /// on the battlefield, so a copy shows what it copies (rule 707.2), and as it last was once
    /// it left. None for an ability with no source, or one whose source is face down.
    pub(crate) fn ability_source_look(
        &self,
        ab: &crate::object::AbilityOnStack,
    ) -> Option<(String, Option<crate::copy::ArtSource>)> {
        if let Some(group) = self.battlefield.find(ab.source_group_id) {
            if group.state.face_down {
                return None;
            }
            let name = self.compute_characteristics(group).name;
            return Some((name, self.art_source_of_object(group.id)));
        }
        let snap = ab.source_snapshot.as_deref()?;
        if snap.state.face_down {
            return None;
        }
        let art = match &snap.state.kind {
            ObjectKind::Card(oracle_id) => Some(crate::copy::ArtSource::Card {
                oracle_id: oracle_id.clone(),
                face: snap.state.current_face,
            }),
            ObjectKind::Token(token) => Some(match &token.copy_art {
                Some(art) => (**art).clone(),
                None => crate::copy::ArtSource::Token(Box::new(token.clone())),
            }),
            ObjectKind::Ability(_) => None,
        };
        Some((self.permanent_name(&snap.state), art))
    }

    /// The name of a permanent for a question about its ability: the name of the face it shows.
    pub(crate) fn permanent_name(&self, state: &ObjectState) -> String {
        match &state.kind {
            ObjectKind::Card(id) => self
                .catalog
                .get(id)
                .map(|def| def.active_face(state).name.clone())
                .unwrap_or_else(|| self.object_name(state)),
            _ => self.object_name(state),
        }
    }

    /// What an activated or triggered ability of a permanent says, with `chosen_modes` for a
    /// modal one: the modes chosen, or else the line of rules text it came from.
    pub(crate) fn ability_asker(
        &self,
        source_group: crate::object::GroupId,
        source: &ObjectState,
        ability: &Ability,
        chosen_modes: &[usize],
    ) -> Asker {
        let text = chosen_mode_text(ability, chosen_modes).unwrap_or_else(|| {
            self.ability_rules_text(self.get_card_def(&source.kind), ability)
                .unwrap_or_default()
        });
        // A permanent on the battlefield goes by the name it has now, such as the name of what
        // it copies (rule 707.2).
        let source_name = self
            .battlefield
            .find(source_group)
            .filter(|group| !group.state.face_down)
            .map(|group| self.compute_characteristics(group).name)
            .unwrap_or_else(|| self.permanent_name(source));
        Asker { source_name, text }
    }

    /// What the spell or ability on the stack in group `id` says, or nothing when it is gone.
    pub(crate) fn stack_group_asker(&self, id: crate::object::GroupId) -> Asker {
        self.stack
            .find(id)
            .map(|g| self.stack_object_asker(&g.state))
            .unwrap_or_default()
    }

    /// What the ability of an entering permanent that lets it enter as a copy says
    /// ("You may have this creature enter as a copy of ...").
    pub(crate) fn enters_as_copy_asker(&self, state: &ObjectState) -> Asker {
        let text = self
            .get_card_def(&state.kind)
            .and_then(|def| {
                let face = def.active_face(state);
                face.abilities
                    .iter()
                    .zip(&face.ability_texts)
                    .find(|(ability, _)| {
                        matches!(ability, Ability::Static(sa) if sa.replacement.as_ref().is_some_and(
                            |r| matches!(r.kind, mtg_ir::replacement::ReplacementKind::EntersAsCopy { .. })
                        ))
                    })
                    .map(|(_, text)| text.clone())
            })
            .unwrap_or_default();
        Asker {
            source_name: self.permanent_name(state),
            text,
        }
    }

    /// What a spell cast as `face` says: the text of its spell abilities, with only the modes
    /// chosen for a modal one. A fused split card says the text of both halves.
    pub(crate) fn spell_asker(
        def: &CardDef,
        face: &CardFace,
        fused: bool,
        chosen_modes: &[usize],
    ) -> Asker {
        if fused && def.faces.len() >= 2 {
            let text = def.faces[..2]
                .iter()
                .map(|face| spell_text(face, chosen_modes))
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            return Asker {
                source_name: def.name.clone(),
                text,
            };
        }
        Asker {
            source_name: face.name.clone(),
            text: spell_text(face, chosen_modes),
        }
    }

    /// What a spell or ability on the stack says, for choosing new targets for a copy of it.
    pub(crate) fn stack_object_asker(&self, state: &ObjectState) -> Asker {
        match &state.kind {
            ObjectKind::Card(id) => self
                .catalog
                .get(id)
                .map(|def| {
                    Self::spell_asker(
                        &def,
                        def.active_face(state),
                        state.is_fused,
                        &state.chosen_modes,
                    )
                })
                .unwrap_or_default(),
            ObjectKind::Ability(ab) => {
                let source =
                    self.snapshot_def(ab.source_snapshot.as_deref(), ab.source_card_id.as_deref());
                let source_name = match self.ability_source_look(ab) {
                    Some((name, _)) => name,
                    None => self.object_name(state),
                };
                let text = ab
                    .ability
                    .as_ref()
                    .map(|ability| {
                        chosen_mode_text(ability, &ab.chosen_modes).unwrap_or_else(|| {
                            self.source_ability_text(
                                ab.source_group_id,
                                source,
                                ab.ability_index,
                                ability,
                            )
                        })
                    })
                    .unwrap_or_default();
                Asker { source_name, text }
            }
            ObjectKind::Token(_) => Asker::default(),
        }
    }
}

impl Game {
    /// The words that say what an ability from a source does, on the stack or on its way there:
    /// the hand-written text of an ability that a rule creates, the text of the dungeon room the
    /// venture marker moved into, or the card's line of rules text. An ability with none of these
    /// is described from the ability itself.
    pub(crate) fn source_ability_text(
        &self,
        source_group: crate::object::GroupId,
        source: Option<CardDef>,
        ability_index: Option<usize>,
        ability: &Ability,
    ) -> String {
        if let Ability::Triggered(trigger) = ability
            && let Some(text) = crate::monarch::inherent_trigger_text(source_group, trigger)
        {
            return text.to_string();
        }
        if let Some(text) = source
            .as_ref()
            .and_then(|def| room_text(&def.face, ability_index, ability))
        {
            return text;
        }
        self.ability_rules_text(source, ability)
            .unwrap_or_else(|| describe_ability(ability))
    }
}

/// The text of the dungeon room whose ability this is (rule 309.4c): the room's name and the
/// words of its ability, such as "Archives: Draw a card."
fn room_text(face: &CardFace, room: Option<usize>, ability: &Ability) -> Option<String> {
    let Ability::Triggered(trigger) = ability else {
        return None;
    };
    let room = face.rooms.get(room?)?;
    if room.effects != trigger.effects {
        return None;
    }
    let words = if room.text.is_empty() {
        describe_ability(&Ability::Spell(room.effects.clone()))
    } else {
        room.text.clone()
    };
    Some(format!("{}: {words}", room.name))
}

/// What an ability that no card prints does, in words made from the ability itself: an ability
/// that a rule creates, such as the one of rad counters, or one whose card is not known.
pub(crate) fn describe_ability(ability: &Ability) -> String {
    let words = mtg_text::audit::render_ability(ability);
    let mut chars = words.trim().chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut sentence: String = first.to_uppercase().chain(chars).collect();
    if !sentence.ends_with('.') {
        sentence.push('.');
    }
    sentence
}

/// The line of rules text of a card that is exactly `wanted`.
fn printed_text(def: &CardDef, wanted: &Ability) -> Option<String> {
    def.faces
        .iter()
        .flat_map(|face| face.abilities.iter().zip(&face.ability_texts))
        .find(|(ability, text)| *ability == wanted && !text.is_empty())
        .map(|(_, text)| text.clone())
}

/// The text of the modes chosen for a modal ability, one mode a line. None when the ability is
/// not modal or no mode is chosen.
fn chosen_mode_text(ability: &Ability, chosen_modes: &[usize]) -> Option<String> {
    let modes = ability.modal_modes()?;
    let lines: Vec<&str> = chosen_modes
        .iter()
        .filter_map(|&i| modes.modes.get(i))
        .map(|mode| mode.description.as_str())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The text of the spell abilities of a face, one line each. A face with no spell ability,
/// such as an Aura, says the text of its other abilities, which say what it does.
fn spell_text(face: &CardFace, chosen_modes: &[usize]) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut push = |line: String| {
        if !line.is_empty() && !lines.contains(&line) {
            lines.push(line);
        }
    };
    let spells = face
        .abilities
        .iter()
        .zip(&face.ability_texts)
        .filter(|(ability, _)| matches!(ability, Ability::Spell(_)));
    let mut any = false;
    for (ability, text) in spells {
        any = true;
        push(chosen_mode_text(ability, chosen_modes).unwrap_or_else(|| text.clone()));
    }
    if !any {
        for text in &face.ability_texts {
            push(text.clone());
        }
    }
    lines.join("\n")
}

/// The part of a line of rules text that is an ability held inside another ability: the text
/// in quotes when an ability grants it (`Enchanted creature has "Whenever ..."`), or else the
/// sentence that starts with "When", "Whenever" or "At", as a delayed trigger that a spell
/// creates.
fn held_ability_text(text: &str) -> Option<String> {
    for (open, close) in [('"', '"'), ('\u{201c}', '\u{201d}')] {
        if let Some(start) = text.find(open) {
            let rest = &text[start + open.len_utf8()..];
            if let Some(end) = rest.find(close) {
                let inner = rest[..end].trim();
                if !inner.is_empty() {
                    return Some(inner.to_string());
                }
            }
        }
    }
    text.split_inclusive(". ")
        .map(str::trim)
        .find(|sentence| {
            ["When ", "Whenever ", "At "]
                .iter()
                .any(|start| sentence.starts_with(start))
        })
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mtg_ir::effect::Effect;
    use mtg_ir::mode::{Mode, Modes};

    #[test]
    fn takes_the_quoted_ability_a_permanent_grants() {
        assert_eq!(
            held_ability_text(
                "Enchanted creature has \"Whenever this creature attacks, you gain 2 life and scry 1.\""
            )
            .as_deref(),
            Some("Whenever this creature attacks, you gain 2 life and scry 1.")
        );
    }

    #[test]
    fn takes_the_delayed_trigger_sentence_of_a_spell() {
        assert_eq!(
            held_ability_text(
                "Target creature gets +2/+1 and gains reach until end of turn. When that creature leaves the battlefield, you gain 3 life."
            )
            .as_deref(),
            Some("When that creature leaves the battlefield, you gain 3 life.")
        );
    }

    #[test]
    fn has_nothing_for_a_line_without_a_trigger() {
        assert_eq!(held_ability_text("Draw a card."), None);
    }

    fn mode(description: &str) -> Mode {
        Mode {
            description: description.to_string(),
            effects: Vec::new(),
            targets: Vec::new(),
            costs: Vec::new(),
            pawprints: 0,
        }
    }

    #[test]
    fn a_modal_spell_says_only_the_modes_chosen() {
        let modal = Ability::Spell(vec![Effect::Modal(Modes {
            modes: vec![
                mode("Draw a card."),
                mode("You gain 3 life."),
                mode("Scry 2."),
            ],
            selection: mtg_ir::mode::ModeSelection::Exact(2),
            kicked_selection: None,
            allow_repeat: false,
            chooser: mtg_ir::mode::ModeChooser::Controller,
        })]);
        let face = CardFace {
            abilities: vec![modal],
            ability_texts: vec!["Choose two -".to_string()],
            ..CardFace::inert("Test Charm")
        };
        assert_eq!(spell_text(&face, &[0, 2]), "Draw a card.\nScry 2.");
        // Before the modes are chosen, it says the line of rules text.
        assert_eq!(spell_text(&face, &[]), "Choose two -");
    }

    #[test]
    fn a_face_says_each_line_once_and_an_aura_says_its_other_abilities() {
        let face = CardFace {
            abilities: vec![Ability::Spell(Vec::new()), Ability::Spell(Vec::new())],
            ability_texts: vec!["Destroy target creature.".to_string(); 2],
            ..CardFace::inert("Test Murder")
        };
        assert_eq!(spell_text(&face, &[]), "Destroy target creature.");
        let aura = CardFace {
            abilities: vec![Ability::Keyword(mtg_ir::keyword::KeywordId::Flying)],
            ability_texts: vec!["Enchanted creature has flying.".to_string()],
            ..CardFace::inert("Test Wings")
        };
        assert_eq!(spell_text(&aura, &[]), "Enchanted creature has flying.");
    }
}
