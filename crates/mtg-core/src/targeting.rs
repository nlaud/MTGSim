use crate::game::*;
use crate::keywords::*;
use crate::layers::FilterSource;
use crate::object::{AbilityKind, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use mtg_ir::obj_ref::{ObjProperty, ObjRef, Value};
use mtg_ir::target::TargetFilter;
use mtg_ir::{CardType, Filter};

fn asks_about_the_source(filter: &Filter) -> bool {
    match filter {
        Filter::ConvokedSource | Filter::CrewedSource | Filter::SaddledSource => true,
        Filter::PropertyCompare { value, .. } => source_property(value).is_some(),
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(asks_about_the_source),
        Filter::Not(inner) => asks_about_the_source(inner),
        _ => false,
    }
}

fn source_property(value: &Value) -> Option<&ObjProperty> {
    match value {
        Value::Property {
            of: ObjRef::Source,
            prop,
        } => Some(prop),
        _ => None,
    }
}

impl Game {
    fn with_source_known(&self, filter: &Filter, group: &Group, source: GroupId) -> Filter {
        let all = |parts: &[Filter]| {
            parts
                .iter()
                .map(|part| self.with_source_known(part, group, source))
                .collect()
        };
        match filter {
            Filter::ConvokedSource if self.convoked_the_source(group, Some(source)) => {
                Filter::And(Vec::new())
            }
            Filter::ConvokedSource => Filter::Or(Vec::new()),
            Filter::CrewedSource => {
                let crewed = self
                    .cast_state(Some(source))
                    .is_some_and(|vehicle| crate::keywords::crew::crewed(&group.state, vehicle));
                if crewed {
                    Filter::And(Vec::new())
                } else {
                    Filter::Or(Vec::new())
                }
            }
            Filter::SaddledSource => {
                let saddled = self
                    .cast_state(Some(source))
                    .is_some_and(|mount| crate::keywords::saddle::saddled_it(&group.state, mount));
                if saddled {
                    Filter::And(Vec::new())
                } else {
                    Filter::Or(Vec::new())
                }
            }
            Filter::PropertyCompare { prop, cmp, value } => {
                let value = match source_property(value) {
                    Some(wanted) => {
                        let source = self.source_of_ability(source);
                        let known = self.known_property(Some(source), None, wanted);
                        Box::new(Value::Fixed(Qty::from(known)))
                    }
                    None => value.clone(),
                };
                Filter::PropertyCompare {
                    prop: prop.clone(),
                    cmp: *cmp,
                    value,
                }
            }
            Filter::And(parts) => Filter::And(all(parts)),
            Filter::Or(parts) => Filter::Or(all(parts)),
            Filter::Not(inner) => {
                Filter::Not(Box::new(self.with_source_known(inner, group, source)))
            }
            other => other.clone(),
        }
    }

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
        let named;
        let filter = if asks_about_the_source(filter) {
            named = self.with_source_known(filter, group, source.group());
            &named
        } else {
            filter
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

    /// Whether the permanent matches, or matched as it last existed on the battlefield (rule
    /// 608.2h).
    pub(crate) fn object_matches_or_did(
        &self,
        id: GroupId,
        filter: &Filter,
        source: GroupId,
        viewer: usize,
    ) -> bool {
        match self.battlefield.find(id) {
            Some(group) => self.matches_static_ability_filter(group, filter, source, viewer),
            None => self
                .lki
                .get(id)
                .is_some_and(|before| self.snapshot_matches_filter(before, filter, source, viewer)),
        }
    }

    /// How many permanents of `group` match, seen from one member of the pile `source`.
    pub(crate) fn matching_in_group(
        &self,
        group: &Group,
        filter: &Filter,
        source: GroupId,
        viewer: usize,
    ) -> Qty {
        FilterSource::count_in(group, source, |from| {
            self.matches_static_ability_filter(group, filter, from, viewer)
        })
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

    fn filter_source_state(&self, source: GroupId) -> Option<&ObjectState> {
        self.battlefield
            .find(source)
            .or_else(|| self.stack.find(source))
            .map(|g| &g.state)
            .or_else(|| self.lki.get(source).map(|snapshot| &snapshot.state))
    }

    fn filter_source_chosen(&self, source: GroupId) -> Option<&mtg_ir::ChosenValue> {
        self.filter_source_state(source)?.chosen.as_ref()
    }

    pub(crate) fn printed_characteristics(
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
            Filter::HauntedBySource => {
                source.is_some_and(|source| state.haunted_by.contains(&source))
            }
            Filter::AssimilatedWithSource => source.is_some() && state.assimilated_with == source,
            Filter::Stickered => !state.stickers.is_empty(),
            Filter::SameNameAsSelf | Filter::DifferentNameThanSelf => {
                crate::layers::name_filter_matches(
                    filter,
                    self.printed_characteristics(state).name_key().as_deref(),
                    source.and_then(|s| self.source_name_key(s)).as_deref(),
                )
            }
            Filter::TargetCount(n) => {
                state.targets.iter().filter(|t| t.is_chosen()).count() == *n as usize
            }
            Filter::Targets(inner) => state
                .targets
                .iter()
                .any(|t| self.target_matches_filter(t, inner, source, viewer)),
            Filter::TargetsOnly(inner) => {
                !state.targets.is_empty()
                    && state
                        .targets
                        .iter()
                        .filter(|t| t.is_chosen())
                        .all(|t| self.target_matches_filter(t, inner, source, viewer))
            }
            Filter::ControlledByPlayer(p) => state.controller.0 == *p,
            Filter::ControlledBy(player) => {
                source
                    .and_then(|s| self.filter_source_state(s))
                    .and_then(|s| s.named_player(player))
                    == Some(state.controller.0)
            }
            Filter::Owner(tc) => match tc {
                mtg_ir::filter::TargetController::You => state.owner.0 == viewer,
                mtg_ir::filter::TargetController::Opponent => state.owner.0 != viewer,
            },
            Filter::OwnedByPlayer(p) => state.owner.0 == *p,
            Filter::Token => matches!(state.kind, ObjectKind::Token(_)),
            Filter::Commander => !state.commander_ids().is_empty(),
            Filter::FaceDown => state.face_down,
            Filter::Transformed => {
                crate::multiface::is_transformed_permanent(self.catalog.as_ref(), state)
            }
            Filter::RingBearer => {
                state.ring_bearer_for == Some(viewer) && state.controller.0 == viewer
            }
            Filter::Kicked => state.times_kicked() > 0,
            Filter::Suspected => state.suspected,
            Filter::InChosenSector => false,
            Filter::InSector(sector) => state.sector == Some(*sector),
            Filter::Renowned => state.renowned,
            Filter::Harnessed => state.harnessed,
            Filter::Saddled => state.saddled,
            Filter::CantBeBeamedUp => false,
            Filter::TougherThanPower => {
                self.get_object_property(state, ObjProperty::Toughness)
                    > self.get_object_property(state, ObjProperty::Power)
            }
            Filter::HasKeyword(kind) => self.printed_characteristics(state).has_keyword(*kind),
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
                let wanted = match (&**value, source) {
                    (Value::Fixed(wanted), _) => wanted.to_i64().unwrap_or(0),
                    (value, Some(source)) if !crate::ir_facts::layers_value_unread(value) => {
                        self.eval_board_value(value, viewer, source)
                    }
                    _ => return false,
                };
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
                    ObjectKind::Token(_) | ObjectKind::Card(_) => face.colors(),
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
            TargetChoice::Object(gid) => match (self.battlefield.find(*gid), source) {
                (Some(group), Some(source)) => {
                    self.matches_static_ability_filter(group, filter, source, viewer)
                }
                (permanent, _) => permanent
                    .or_else(|| self.stack.find(*gid))
                    .is_some_and(|g| self.state_matches_filter(&g.state, filter, source, viewer)),
            },
            TargetChoice::Skipped => false,
            TargetChoice::Player(_) => matches!(filter, Filter::And(parts) if parts.is_empty()),
        }
    }

    pub fn get_legal_target_choices(
        &self,
        seat: usize,
        filter: &TargetFilter,
        from: Option<Source>,
    ) -> Vec<TargetChoice> {
        let source = from.map(|s| s.id);
        let mut choices = Vec::new();
        match filter {
            TargetFilter::AnyTarget => {
                for g in &self.battlefield.groups {
                    let chars = self.compute_characteristics(g);
                    if chars.card_types.contains(&CardType::Creature)
                        || chars.card_types.contains(&CardType::Planeswalker)
                        || chars.card_types.contains(&CardType::Battle)
                    {
                        choices.push(TargetChoice::Object(g.id));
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
                    if self
                        .matching_in_group(g, f, source.unwrap_or(g.id), seat)
                        .is_positive()
                    {
                        choices.push(TargetChoice::Object(g.id));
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
                        choices.extend(self.get_legal_target_choices(seat, &opp_filter, from));
                    }
                }
            }
        }
        choices.retain(|c| match c {
            TargetChoice::Skipped => false,
            TargetChoice::Player(p) => !self.player_forbids_target(p.0, from, seat),
            TargetChoice::Object(gid) => self
                .battlefield
                .find(*gid)
                .is_none_or(|group| !self.permanent_forbids_target(group, from, seat)),
        });
        choices
    }
}
