//! Filters and legal targets (rules 115 and 608.2b).

use crate::game::*;
use crate::keywords::*;
use crate::object::{AbilityKind, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use mtg_ir::obj_ref::Value;
use mtg_ir::target::TargetFilter;
use mtg_ir::{CardType, Filter};

impl Game {
    fn source_name_key(&self, source_id: GroupId) -> Option<String> {
        if let Some(g) = self.battlefield.find(source_id) {
            return self.compute_characteristics(g).name_key();
        }
        if let Some(g) = self.stack.find(source_id) {
            return crate::continuous::ComputedCharacteristics::from_base(
                &g.state,
                self.catalog.as_ref(),
            )
            .name_key();
        }
        self.lki.get(source_id).and_then(|snap| {
            crate::continuous::ComputedCharacteristics::from_base(
                &snap.state,
                self.catalog.as_ref(),
            )
            .name_key()
        })
    }

    /// Whether an object with these characteristics matches a filter, as an ability of `source`
    /// that `viewer` controls sees it.
    pub(crate) fn chars_match(
        &self,
        chars: &crate::continuous::ComputedCharacteristics,
        group: &Group,
        filter: &Filter,
        source: GroupId,
        viewer: usize,
    ) -> bool {
        let source_name = if source == group.id {
            chars.name_key()
        } else {
            self.source_name_key(source)
        };
        crate::layers::chars_match_filter(
            chars,
            group,
            filter,
            source,
            source_name.as_deref(),
            viewer,
            &self.battlefield.groups,
        )
    }

    pub fn matches_filter_static(&self, group: &Group, filter: &Filter, viewer: usize) -> bool {
        let chars = self.compute_characteristics(group);
        self.chars_match(&chars, group, filter, group.id, viewer)
    }

    pub fn matches_static_ability_filter(
        &self,
        group: &Group,
        filter: &Filter,
        source_id: GroupId,
        viewer: usize,
    ) -> bool {
        let chars = self.compute_characteristics(group);
        self.chars_match(&chars, group, filter, source_id, viewer)
    }

    /// How many permanents of the pile `source` have a static ability with this filter that
    /// affects one permanent of `group`. For a permanent of that same pile, the rest of the pile
    /// are other permanents.
    pub(crate) fn static_copies_on(
        &self,
        group: &Group,
        filter: &Filter,
        source: &Group,
        viewer: usize,
    ) -> u32 {
        let hits = |id| self.matches_static_ability_filter(group, filter, id, viewer);
        let pile = source.copies() as u32;
        if group.id != source.id {
            return if hits(source.id) { pile } else { 0 };
        }
        let others = if pile > 1 && hits(crate::layers::ANOTHER_OF_PILE) {
            pile - 1
        } else {
            0
        };
        u32::from(hits(source.id)) + others
    }

    /// Evaluates a filter against one object, including mana value, power and toughness
    /// comparisons. `viewer` is the seat that "you control" refers to.
    pub fn state_matches_filter(
        &self,
        state: &ObjectState,
        filter: &Filter,
        viewer: usize,
    ) -> bool {
        match filter {
            Filter::SelfRef => true,
            Filter::DealtDamageThisTurn => state.marked_damage > 0,
            // Needs the source that chose; callers that know it use `chars_match_filter`.
            Filter::ChosenColor
            | Filter::ChosenName
            | Filter::ChosenType
            | Filter::CreatedWithSource => false,
            Filter::Stickered => !state.stickers.is_empty(),
            // Compared with the object the ability is on, where that object is known.
            Filter::SameNameAsSelf | Filter::DifferentNameThanSelf => true,
            // What a spell or ability targets, as it was chosen (rule 115.9).
            Filter::TargetCount(n) => state.targets.len() == *n as usize,
            Filter::Targets(inner) => state
                .targets
                .iter()
                .any(|t| self.target_matches_filter(t, inner, viewer)),
            Filter::TargetsOnly(inner) => {
                !state.targets.is_empty()
                    && state
                        .targets
                        .iter()
                        .all(|t| self.target_matches_filter(t, inner, viewer))
            }
            Filter::ControlledByPlayer(p) => state.controller.0 == *p,
            Filter::OwnedByPlayer(p) => state.owner.0 == *p,
            Filter::Token => matches!(state.kind, ObjectKind::Token(_)),
            Filter::Commander => !state.commander_ids().is_empty(),
            Filter::FaceDown => state.face_down,
            Filter::ActivatedThisTurn => state.activations_this_turn.values().any(|n| *n > 0),
            // Only a permanent can be modified (rule 700.9); one that left the battlefield is
            // judged by its last known information instead.
            Filter::Modified => false,
            Filter::And(filters) => filters
                .iter()
                .all(|f| self.state_matches_filter(state, f, viewer)),
            Filter::Or(filters) => filters
                .iter()
                .any(|f| self.state_matches_filter(state, f, viewer)),
            Filter::Not(inner) => !self.state_matches_filter(state, inner, viewer),
            Filter::PropertyCompare { prop, cmp, value } => {
                let Value::Fixed(wanted) = &**value else {
                    return false;
                };
                let wanted = wanted.to_i64().unwrap_or(0);
                cmp.compare_i64(self.get_object_property(state, prop.clone()), wanted)
            }
            Filter::HasPrepareSpell | Filter::HasOmen | Filter::HasAdventure if state.face_down => {
                false
            }
            Filter::HasPrepareSpell => self
                .get_card_def(&state.kind)
                .is_some_and(|d| d.layout == mtg_ir::CardLayout::Prepare),
            Filter::HasOmen => self.get_card_def(&state.kind).is_some_and(|d| d.has_omen()),
            Filter::HasAdventure => self
                .get_card_def(&state.kind)
                .is_some_and(|d| d.has_adventure()),
            leaf => {
                let Some(def) = self.get_card_def(&state.kind) else {
                    return false;
                };
                let face = def.seen_face(state);
                let colors = match &state.kind {
                    ObjectKind::Token(t) if !state.face_down => t.colors.clone(),
                    ObjectKind::Token(_) | ObjectKind::Card(_) => face
                        .mana_cost
                        .as_ref()
                        .map(|c| c.colors())
                        .unwrap_or_default(),
                    ObjectKind::Ability(_) => Vec::new(),
                };
                leaf.matches_static(
                    &face.card_types,
                    &face.supertypes,
                    &face.subtypes,
                    &colors,
                    state.tapped,
                    state.controller.0 == viewer,
                )
            }
        }
    }

    /// Whether an ability on the stack matches a filter. "Triggered ability" and "activated
    /// ability" are told apart here, because they depend on how the ability got on the stack.
    pub(crate) fn stack_ability_matches(
        &self,
        state: &ObjectState,
        filter: &Filter,
        viewer: usize,
    ) -> bool {
        match filter {
            Filter::TriggeredAbility | Filter::ActivatedAbility => {
                let ObjectKind::Ability(ab) = &state.kind else {
                    return false;
                };
                let triggered = ab.kind == AbilityKind::Triggered;
                triggered == matches!(filter, Filter::TriggeredAbility)
            }
            Filter::And(parts) => parts
                .iter()
                .all(|f| self.stack_ability_matches(state, f, viewer)),
            Filter::Or(parts) => parts
                .iter()
                .any(|f| self.stack_ability_matches(state, f, viewer)),
            Filter::Not(inner) => !self.stack_ability_matches(state, inner, viewer),
            other => self.state_matches_filter(state, other, viewer),
        }
    }

    /// Whether a chosen target is an object that matches the filter now, or a player when the
    /// filter names no object kind (rule 115.9b).
    fn target_matches_filter(&self, target: &TargetChoice, filter: &Filter, viewer: usize) -> bool {
        match target {
            TargetChoice::Object(gid) => self
                .battlefield
                .find(*gid)
                .map(|g| self.state_matches_filter(&g.state, filter, viewer))
                .or_else(|| {
                    self.stack
                        .find(*gid)
                        .map(|g| self.state_matches_filter(&g.state, filter, viewer))
                })
                .unwrap_or(false),
            TargetChoice::Player(_) => matches!(filter, Filter::And(parts) if parts.is_empty()),
        }
    }

    pub fn get_legal_target_choices(
        &self,
        seat: usize,
        filter: &TargetFilter,
    ) -> Vec<TargetChoice> {
        self.get_legal_target_choices_from(seat, filter, None)
    }

    /// Legal targets for a spell or ability. `source` is the object the target is chosen for,
    /// which "another" in the filter excludes; without it every object is its own source.
    pub fn get_legal_target_choices_from(
        &self,
        seat: usize,
        filter: &TargetFilter,
        source: Option<GroupId>,
    ) -> Vec<TargetChoice> {
        let mut choices = Vec::new();
        match filter {
            TargetFilter::AnyTarget => {
                for g in &self.battlefield.groups {
                    let chars = self.compute_characteristics(g);
                    if chars.card_types.contains(&CardType::Creature)
                        || chars.card_types.contains(&CardType::Planeswalker)
                        || chars.card_types.contains(&CardType::Battle)
                    {
                        let is_opp = chars.controller != seat;
                        if !is_untargetable_by(&chars.keywords, is_opp) {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
                for s in 0..self.players.len() {
                    if !self.players[s].lost {
                        choices.push(TargetChoice::Player(PlayerId(s)));
                    }
                }
            }
            TargetFilter::Player => {
                for s in 0..self.players.len() {
                    if !self.players[s].lost {
                        choices.push(TargetChoice::Player(PlayerId(s)));
                    }
                }
            }
            TargetFilter::Opponent => {
                for s in 0..self.players.len() {
                    if s != seat && !self.players[s].lost {
                        choices.push(TargetChoice::Player(PlayerId(s)));
                    }
                }
            }
            TargetFilter::Permanent(f) => {
                for g in &self.battlefield.groups {
                    if self.matches_static_ability_filter(g, f, source.unwrap_or(g.id), seat) {
                        let chars = self.compute_characteristics(g);
                        let is_opp = chars.controller != seat;
                        if !is_untargetable_by(&chars.keywords, is_opp) {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
            }
            TargetFilter::CardInYourGraveyard(f) => {
                for g in &self.players[seat].graveyard.runs {
                    if matches!(g.state.kind, ObjectKind::Card(_))
                        && self.state_matches_filter(&g.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(g.id));
                    }
                }
            }
            TargetFilter::CardInAnyGraveyard(f) => {
                for p in &self.players {
                    for g in &p.graveyard.runs {
                        if matches!(g.state.kind, ObjectKind::Card(_))
                            && self.state_matches_filter(&g.state, f, seat)
                        {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
            }
            TargetFilter::Spell(f) => {
                // A spell on the stack, not an ability, and never the spell that targets
                // (rule 115.5).
                for r in &self.stack.runs {
                    if Some(r.id) != source
                        && !matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.state_matches_filter(&r.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(r.id));
                    }
                }
            }
            TargetFilter::Ability(f) => {
                for r in &self.stack.runs {
                    if Some(r.id) != source
                        && matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.stack_ability_matches(&r.state, f, seat)
                    {
                        choices.push(TargetChoice::Object(r.id));
                    }
                }
            }
            TargetFilter::PerOpponent(inner) => {
                for (other_seat, _) in self.players.iter().enumerate() {
                    if other_seat != seat {
                        let opp_filter = match &**inner {
                            TargetFilter::Permanent(f) => {
                                TargetFilter::Permanent(Filter::And(vec![
                                    f.clone(),
                                    Filter::ControlledByPlayer(other_seat),
                                ]))
                            }
                            other => other.clone(),
                        };
                        choices.extend(self.get_legal_target_choices_from(
                            seat,
                            &opp_filter,
                            source,
                        ));
                    }
                }
            }
        }
        // A player with hexproof or shroud can't be chosen (rule 113.1b).
        choices.retain(|c| match c {
            TargetChoice::Player(p) => !self.player_untargetable_by(p.0, seat),
            TargetChoice::Object(_) => true,
        });
        choices
    }
}
