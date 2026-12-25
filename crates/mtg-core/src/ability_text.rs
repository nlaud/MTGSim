use crate::catalog::CardDef;
use crate::game::Game;
use crate::object::{ObjectKind, ObjectState};
use crate::view::AbilityText;
use crate::zone::ObjectSnapshot;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asker {
    pub source_name: String,
    pub text: String,
}

impl Asker {
    fn worded_as_cast_for(mut self, keyword: Option<mtg_ir::KeywordId>) -> Self {
        if let Some(text) =
            keyword.and_then(|keyword| mtg_text::text_as_cast_for(keyword, &self.text))
        {
            self.text = text;
        }
        self
    }
}

impl Game {
    pub(crate) fn ability_rules_text(
        &self,
        source: Option<CardDef>,
        wanted: &Ability,
    ) -> Option<String> {
        let others = self
            .battlefield
            .groups
            .iter()
            .chain(self.stack.iter_top_to_bottom())
            .chain(self.exile.groups.iter())
            .chain(
                self.players
                    .iter()
                    .flat_map(|p| p.graveyard.iter_top_to_bottom()),
            )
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
                    let named = |line: &str| line.replace("~granter", &face.name);
                    if let Some(meaning) =
                        crate::keywords::stack_text::of_printed(ability, &named(text), wanted)
                    {
                        return Some(meaning);
                    }
                    if text.is_empty() {
                        continue;
                    }
                    if stands_for(ability, wanted) {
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

    pub fn ability_texts(&self) -> Vec<AbilityText> {
        self.ability_texts_with_hands(|_| true)
    }

    pub fn ability_texts_seen_by(&self, viewer: usize) -> Vec<AbilityText> {
        self.ability_texts_with_hands(|seat| self.hand_is_seen_by(seat, viewer))
    }

    fn ability_texts_with_hands(&self, sees_hand: impl Fn(usize) -> bool) -> Vec<AbilityText> {
        let mut texts = Vec::new();
        for group in &self.battlefield.groups {
            let def = (!group.state.face_down)
                .then(|| self.get_card_def(&group.state.kind))
                .flatten();
            let chars = self.compute_characteristics(group);
            for (ability_index, entry) in chars.abilities.iter().enumerate() {
                let ability = &entry.ability;
                let Ability::Activated {
                    is_mana_ability, ..
                } = ability
                else {
                    continue;
                };
                let text = match def.as_ref().and_then(|d| printed_text(d, ability)) {
                    Some(text) => text,
                    None if *is_mana_ability && entry.granter.is_none() => {
                        describe_ability(ability)
                    }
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
        for group in self
            .players
            .iter()
            .flat_map(|p| p.graveyard.iter_top_to_bottom())
        {
            let Some(def) = self.get_card_def(&group.state.kind) else {
                continue;
            };
            let face = def.active_face(&group.state);
            for (ability_index, (ability, text)) in
                face.abilities.iter().zip(&face.ability_texts).enumerate()
            {
                if Self::ability_functions_in_zone(ability, mtg_ir::zone::ZoneKind::Graveyard)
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
        for group in self
            .players
            .iter()
            .filter(|p| sees_hand(p.seat))
            .flat_map(|p| p.hand.groups.iter())
        {
            let Some(def) = self.get_card_def(&group.state.kind) else {
                continue;
            };
            let face = def.active_face(&group.state);
            for (ability_index, (ability, text)) in
                face.abilities.iter().zip(&face.ability_texts).enumerate()
            {
                let is_special = matches!(ability, Ability::KeywordWith(k)
                    if matches!(k.kind, mtg_ir::KeywordId::Suspend | mtg_ir::KeywordId::Foretell | mtg_ir::KeywordId::Plot));
                if (is_special
                    || Self::ability_functions_in_zone(ability, mtg_ir::zone::ZoneKind::Hand))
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

    fn snapshot_def(
        &self,
        snapshot: Option<&ObjectSnapshot>,
        card_id: Option<&str>,
    ) -> Option<CardDef> {
        snapshot
            .and_then(|snap| self.get_card_def(&snap.state.kind))
            .or_else(|| card_id.and_then(|id| self.catalog.peek(id)).cloned())
    }

    pub(crate) fn ability_source_look(
        &self,
        ab: &crate::object::AbilityOnStack,
    ) -> Option<(String, Option<crate::copy::ArtSource>)> {
        if let Some(group) = self.battlefield.find(ab.source_group_id) {
            if group.state.face_down {
                return None;
            }
            let name = self.compute_characteristics(group).name.clone();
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
            ObjectKind::Token(token) => {
                Some(match &token.face_up(snap.state.current_face).copy_art {
                    Some(art) => (**art).clone(),
                    None => crate::copy::ArtSource::Token(Box::new(token.clone())),
                })
            }
            ObjectKind::Ability(_) => None,
        };
        Some((self.permanent_name(&snap.state), art))
    }

    pub(crate) fn permanent_name(&self, state: &ObjectState) -> String {
        match &state.kind {
            ObjectKind::Card(id) => self
                .catalog
                .peek(id)
                .map(|def| def.active_face(state).name.clone())
                .unwrap_or_else(|| self.public_object_name(state)),
            _ => self.public_object_name(state),
        }
    }

    pub(crate) fn ability_asker(
        &self,
        source_group: crate::object::GroupId,
        source: &ObjectState,
        ability: &Ability,
        chosen_modes: &[usize],
    ) -> Asker {
        let text = chosen_mode_text(ability, chosen_modes).unwrap_or_else(|| {
            self.ability_rules_text(self.get_card_def(&source.kind), ability)
                .map(|text| explained_on_the_stack(ability, text))
                .unwrap_or_default()
        });
        let source_name = self
            .battlefield
            .find(source_group)
            .filter(|group| !group.state.face_down)
            .map(|group| self.compute_characteristics(group).name.clone())
            .unwrap_or_else(|| self.permanent_name(source));
        Asker { source_name, text }
    }

    pub(crate) fn stack_group_asker(&self, id: crate::object::GroupId) -> Asker {
        self.stack
            .find(id)
            .map(|g| self.stack_object_asker(&g.state))
            .unwrap_or_default()
    }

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

    pub(crate) fn cast_asker(
        def: &CardDef,
        face: &CardFace,
        pending: &crate::game::PendingCast,
    ) -> Asker {
        let cast_for = pending.keyword_cast.as_ref().map(|cast| cast.keyword);
        let printed = Self::spell_asker(def, face, pending.is_fused, &pending.chosen_modes);
        printed.worded_as_cast_for(cast_for)
    }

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

    pub(crate) fn stack_object_asker(&self, state: &ObjectState) -> Asker {
        match &state.kind {
            ObjectKind::Card(id) => self
                .catalog
                .peek(id)
                .map(|def| {
                    Self::spell_asker(
                        def,
                        def.active_face(state),
                        state.is_fused,
                        &state.chosen_modes,
                    )
                    .worded_as_cast_for(state.cast_for)
                })
                .unwrap_or_default(),
            ObjectKind::Ability(ab) => {
                let source =
                    self.snapshot_def(ab.source_snapshot.as_deref(), ab.source_card_id.as_deref());
                let source_name = match self.ability_source_look(ab) {
                    Some((name, _)) => name,
                    None => self.public_object_name(state),
                };
                let ward_text = match (&ab.ability, ab.effects.as_slice()) {
                    (None, [mtg_ir::effect::Effect::CounterUnlessPays { cost }]) => {
                        let printed = source.iter().flat_map(|def| {
                            def.faces
                                .iter()
                                .flat_map(|face| face.abilities.iter().zip(&face.ability_texts))
                        });
                        Some(crate::keywords::stack_text::of_ward(cost, printed))
                    }
                    _ => None,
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
                    .or(ward_text)
                    .unwrap_or_default();
                Asker { source_name, text }
            }
            ObjectKind::Token(_) => Asker::default(),
        }
    }
}

impl Game {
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
            .map(|text| explained_on_the_stack(ability, text))
            .or_else(|| crate::keywords::unprinted_trigger_text(ability))
            .unwrap_or_else(|| describe_ability(ability))
    }
}

fn explained_on_the_stack(ability: &Ability, text: String) -> String {
    match ability {
        Ability::Triggered(_) | Ability::Activated { .. } => {
            crate::keywords::stack_text::explained(text)
        }
        _ => text,
    }
}

fn room_text(face: &CardFace, room: Option<usize>, ability: &Ability) -> Option<String> {
    let Ability::Triggered(trigger) = ability else {
        return None;
    };
    let room = face.rooms.get(room?)?;
    let effects = room.effects.as_deref().unwrap_or_default();
    if effects != trigger.effects.as_slice() {
        return None;
    }
    let words = if room.text.is_empty() {
        describe_ability(&Ability::Spell(effects.to_vec()))
    } else {
        room.text.clone()
    };
    Some(format!("{}: {words}", room.name))
}

pub(crate) fn describe_ability(ability: &Ability) -> String {
    let words = mtg_text::audit::render_ability(ability);
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut sentence = match words.split_once(": ") {
        Some((cost, effect)) => format!("{}: {}", capitalized(cost), capitalized(effect)),
        None => capitalized(&words),
    };
    if !sentence.is_empty() && !sentence.ends_with('.') {
        sentence.push('.');
    }
    sentence
}

fn capitalized(text: &str) -> String {
    let sentences: Vec<String> = text
        .split(". ")
        .map(|sentence| {
            let mut chars = sentence.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect())
                .unwrap_or_default()
        })
        .collect();
    sentences.join(". ")
}

fn stands_for(printed: &Ability, wanted: &Ability) -> bool {
    printed == wanted
        || matches!(wanted, Ability::Triggered(wanted)
            if matches!(printed, Ability::KeywordWith(_))
                && crate::keywords::triggered_abilities(printed)
                    .any(|trigger| *trigger == *wanted))
}

fn printed_text(def: &CardDef, wanted: &Ability) -> Option<String> {
    def.faces
        .iter()
        .flat_map(|face| face.abilities.iter().zip(&face.ability_texts))
        .find(|(ability, text)| !text.is_empty() && stands_for(ability, wanted))
        .map(|(_, text)| text.clone())
}

fn chosen_mode_text(ability: &Ability, chosen_modes: &[usize]) -> Option<String> {
    let modes = ability.modal_modes()?;
    let lines: Vec<&str> = chosen_modes
        .iter()
        .filter_map(|&i| modes.modes.get(i))
        .map(|mode| mode.description.as_str())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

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
        .filter(|(ability, _)| {
            matches!(ability, Ability::Spell(_))
                || crate::keywords::is_keyword(ability, mtg_ir::KeywordId::Awaken)
        });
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
            instead: None,
            allow_repeat: false,
            chooser: mtg_ir::mode::ModeChooser::Controller,
        })]);
        let face = CardFace {
            abilities: vec![modal],
            ability_texts: vec!["Choose two -".to_string()],
            ..CardFace::inert("Test Charm")
        };
        assert_eq!(spell_text(&face, &[0, 2]), "Draw a card.\nScry 2.");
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
