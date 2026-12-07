//! The rules text of spells and abilities, for the questions that name them: a question such
//! as a request for targets shows the text of the spell or ability that asks, and the order of
//! triggers shows the text of each trigger.

use crate::catalog::CardDef;
use crate::game::Game;
use crate::object::{ObjectKind, ObjectState};
use crate::zone::ObjectSnapshot;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;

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
        let others = self
            .battlefield
            .groups
            .iter()
            .chain(self.stack.runs.iter())
            .chain(self.exile.groups.iter())
            .chain(self.players.iter().flat_map(|p| p.graveyard.runs.iter()))
            .filter_map(|g| self.get_card_def(&g.state.kind));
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
                    if ability == wanted {
                        return Some(text.clone());
                    }
                    let holds_it = !nested.is_empty()
                        && serde_json::to_string(ability).is_ok_and(|json| json.contains(&nested));
                    if holds_it && let Some(part) = held_ability_text(text) {
                        return Some(part);
                    }
                }
            }
        }
        None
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
        source: &ObjectState,
        ability: &Ability,
        chosen_modes: &[usize],
    ) -> Asker {
        let text = chosen_mode_text(ability, chosen_modes).unwrap_or_else(|| {
            self.ability_rules_text(self.get_card_def(&source.kind), ability)
                .unwrap_or_default()
        });
        Asker {
            source_name: self.permanent_name(source),
            text,
        }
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
                let source_name = match &ab.source_snapshot {
                    Some(snap) => self.permanent_name(&snap.state),
                    None => self.object_name(state),
                };
                let text = ab
                    .ability
                    .as_ref()
                    .map(|ability| {
                        chosen_mode_text(ability, &ab.chosen_modes).unwrap_or_else(|| {
                            self.ability_rules_text(source, ability).unwrap_or_default()
                        })
                    })
                    .unwrap_or_default();
                Asker { source_name, text }
            }
            ObjectKind::Token(_) => Asker::default(),
        }
    }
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
