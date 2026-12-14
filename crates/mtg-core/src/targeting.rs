use crate::game::*;
use crate::keywords::*;
use crate::layers::FilterSource;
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

    pub(crate) fn chars_match(
        &self,
        chars: &crate::continuous::ComputedCharacteristics,
        group: &Group,
        filter: &Filter,
        source: impl Into<FilterSource>,
        viewer: usize,
    ) -> bool {
        let source = source.into();
        let source_name = if source.group() == group.id {
            chars.name_key()
        } else {
            self.source_name_key(source.group())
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
        source: impl Into<FilterSource>,
        viewer: usize,
    ) -> bool {
        let chars = self.compute_characteristics(group);
        self.chars_match(&chars, group, filter, source, viewer)
    }

    pub(crate) fn static_copies_on(
        &self,
        group: &Group,
        filter: &Filter,
        source: &Group,
        viewer: usize,
    ) -> u32 {
        let hits =
            |from: FilterSource| self.matches_static_ability_filter(group, filter, from, viewer);
        let pile = source.copies() as u32;
        if group.id != source.id {
            return if hits(FilterSource::Object(source.id)) {
                pile
            } else {
                0
            };
        }
        let others = if pile > 1 && hits(FilterSource::OtherOfPile(source.id)) {
            pile - 1
        } else {
            0
        };
        u32::from(hits(FilterSource::Object(source.id))) + others
    }

    fn filter_source_chosen(&self, source: GroupId) -> Option<&mtg_ir::ChosenValue> {
        self.battlefield
            .find(source)
            .or_else(|| self.stack.find(source))
            .map(|g| &g.state)
            .or_else(|| self.lki.get(source).map(|snapshot| &snapshot.state))
            .and_then(|state| state.chosen.as_ref())
    }

    fn printed_characteristics(
        &self,
        state: &ObjectState,
    ) -> crate::continuous::ComputedCharacteristics {
        crate::continuous::ComputedCharacteristics::from_base(state, self.catalog.as_ref())
    }

    pub fn state_matches_filter(
        &self,
        state: &ObjectState,
        filter: &Filter,
        source: Option<GroupId>,
        viewer: usize,
    ) -> bool {
        match filter {
            Filter::SelfRef => true,
            Filter::DealtDamageThisTurn => state.marked_damage > 0,
            Filter::ChosenColor => match source.and_then(|s| self.filter_source_chosen(s)) {
                Some(mtg_ir::ChosenValue::Color { color }) => {
                    self.state_matches_filter(state, &Filter::Color(*color), source, viewer)
                }
                _ => false,
            },
            Filter::ChosenName => source
                .and_then(|s| self.filter_source_chosen(s)?.name_key())
                .is_some_and(|wanted| {
                    self.printed_characteristics(state).name_key() == Some(wanted)
                }),
            Filter::ChosenType => source
                .and_then(|s| self.filter_source_chosen(s))
                .is_some_and(|chosen| {
                    let printed = self.printed_characteristics(state);
                    chosen.is_type_of(&printed.card_types, &printed.subtypes)
                }),
            Filter::CreatedWithSource => source.is_some() && state.put_with == source,
            Filter::Stickered => !state.stickers.is_empty(),
            Filter::SameNameAsSelf | Filter::DifferentNameThanSelf => {
                crate::layers::name_filter_matches(
                    filter,
                    self.printed_characteristics(state).name_key().as_deref(),
                    source.and_then(|s| self.source_name_key(s)).as_deref(),
                )
            }
            Filter::TargetCount(n) => state.targets.len() == *n as usize,
            Filter::Targets(inner) => state
                .targets
                .iter()
                .any(|t| self.target_matches_filter(t, inner, source, viewer)),
            Filter::TargetsOnly(inner) => {
                !state.targets.is_empty()
                    && state
                        .targets
                        .iter()
                        .all(|t| self.target_matches_filter(t, inner, source, viewer))
            }
            Filter::ControlledByPlayer(p) => state.controller.0 == *p,
            Filter::ControlledBy(player) => {
                **player == mtg_ir::obj_ref::PlayerRef::Chosen
                    && source.and_then(|s| self.filter_source_chosen(s))
                        == Some(&mtg_ir::ChosenValue::Player {
                            seat: state.controller.0,
                        })
            }
            Filter::Owner(tc) => match tc {
                mtg_ir::filter::TargetController::You => state.owner.0 == viewer,
                mtg_ir::filter::TargetController::Opponent => state.owner.0 != viewer,
            },
            Filter::OwnedByPlayer(p) => state.owner.0 == *p,
            Filter::Token => matches!(state.kind, ObjectKind::Token(_)),
            Filter::Commander => !state.commander_ids().is_empty(),
            Filter::FaceDown => state.face_down,
            Filter::ActivatedThisTurn => state.activations_this_turn.values().any(|n| *n > 0),
            Filter::Modified => false,
            Filter::And(filters) => filters
                .iter()
                .all(|f| self.state_matches_filter(state, f, source, viewer)),
            Filter::Or(filters) => filters
                .iter()
                .any(|f| self.state_matches_filter(state, f, source, viewer)),
            Filter::Not(inner) => !self.state_matches_filter(state, inner, source, viewer),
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
                .unwrap_or(true)
            }
        }
    }

    pub(crate) fn stack_ability_matches(
        &self,
        state: &ObjectState,
        filter: &Filter,
        source: Option<GroupId>,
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
                .all(|f| self.stack_ability_matches(state, f, source, viewer)),
            Filter::Or(parts) => parts
                .iter()
                .any(|f| self.stack_ability_matches(state, f, source, viewer)),
            Filter::Not(inner) => !self.stack_ability_matches(state, inner, source, viewer),
            other => self.state_matches_filter(state, other, source, viewer),
        }
    }

    fn target_matches_filter(
        &self,
        target: &TargetChoice,
        filter: &Filter,
        source: Option<GroupId>,
        viewer: usize,
    ) -> bool {
        match target {
            TargetChoice::Object(gid) => self
                .battlefield
                .find(*gid)
                .or_else(|| self.stack.find(*gid))
                .map(|g| self.state_matches_filter(&g.state, filter, source, viewer))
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
                for g in self.players[seat].graveyard.iter_top_to_bottom() {
                    if matches!(g.state.kind, ObjectKind::Card(_))
                        && self.state_matches_filter(&g.state, f, source, seat)
                    {
                        choices.push(TargetChoice::Object(g.id));
                    }
                }
            }
            TargetFilter::CardInAnyGraveyard(f) => {
                for p in &self.players {
                    for g in p.graveyard.iter_top_to_bottom() {
                        if matches!(g.state.kind, ObjectKind::Card(_))
                            && self.state_matches_filter(&g.state, f, source, seat)
                        {
                            choices.push(TargetChoice::Object(g.id));
                        }
                    }
                }
            }
            TargetFilter::Spell(f) => {
                for r in self.stack.iter_top_to_bottom() {
                    if Some(r.id) != source
                        && !matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.state_matches_filter(&r.state, f, source, seat)
                    {
                        choices.push(TargetChoice::Object(r.id));
                    }
                }
            }
            TargetFilter::Ability(f) => {
                for r in self.stack.iter_top_to_bottom() {
                    if Some(r.id) != source
                        && matches!(r.state.kind, ObjectKind::Ability(_))
                        && self.stack_ability_matches(&r.state, f, source, seat)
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
        choices.retain(|c| match c {
            TargetChoice::Player(p) => !self.player_untargetable_by(p.0, seat),
            TargetChoice::Object(_) => true,
        });
        choices
    }
}
