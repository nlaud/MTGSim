use crate::continuous::{ComputedAbility, ComputedCharacteristics};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState, PlayerId, TargetChoice};
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::keyword::{KeywordId, KeywordQuality, ProtectionKeep};
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::PlayerRef;

#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    pub id: GroupId,
    is_ability: bool,
    face: Option<&'a CardFace>,
    entering: Option<&'a ObjectState>,
}

impl<'a> Source<'a> {
    pub fn object(id: GroupId) -> Self {
        Self {
            id,
            is_ability: false,
            face: None,
            entering: None,
        }
    }

    pub fn entering(group: &'a Group) -> Self {
        Self {
            entering: Some(&group.state),
            ..Self::object(group.id)
        }
    }

    pub fn ability_of(id: GroupId) -> Self {
        Self {
            is_ability: true,
            ..Self::object(id)
        }
    }

    pub fn spell(id: GroupId, face: &'a CardFace) -> Self {
        Self {
            face: Some(face),
            ..Self::object(id)
        }
    }
}

struct Holder<'a> {
    id: Option<GroupId>,
    seat: usize,
    colors: &'a [Color],
    abilities: &'a [ComputedAbility],
}

impl<'a> Holder<'a> {
    fn permanent(id: GroupId, chars: &'a ComputedCharacteristics) -> Self {
        Self {
            id: Some(id),
            seat: chars.controller,
            colors: &chars.colors,
            abilities: &chars.abilities,
        }
    }

    fn player(seat: usize, abilities: &'a [ComputedAbility]) -> Self {
        Self {
            id: None,
            seat,
            colors: &[],
            abilities,
        }
    }

    fn entries(
        &self,
        kind: KeywordId,
    ) -> impl Iterator<Item = (&'a ComputedAbility, &'a KeywordQuality)> + use<'a> {
        self.abilities
            .iter()
            .filter_map(move |entry| match &entry.ability {
                Ability::KeywordWith(ka) if ka.kind == kind => {
                    ka.quality.as_ref().map(|quality| (entry, quality))
                }
                _ => None,
            })
    }
}

fn any_color(colors: &[Color]) -> Filter {
    Filter::Or(colors.iter().copied().map(Filter::Color).collect())
}

fn quality_filter(quality: &KeywordQuality, holder: &Holder) -> Option<Filter> {
    Some(match quality {
        KeywordQuality::Filter(filter) => filter.clone(),
        KeywordQuality::Everything => Filter::And(Vec::new()),
        KeywordQuality::Opponents => Filter::Controller(TargetController::Opponent),
        KeywordQuality::EachColor => any_color(&Color::ALL),
        KeywordQuality::EachOfItsColors => any_color(holder.colors),
        KeywordQuality::Player(player) => match player {
            PlayerRef::You => Filter::Controller(TargetController::You),
            other => Filter::ControlledBy(Box::new(other.clone())),
        },
        KeywordQuality::AnyPlayer => return None,
    })
}

fn asks_for_ability(filter: &Filter) -> bool {
    match filter {
        Filter::ActivatedAbility | Filter::TriggeredAbility => true,
        Filter::And(parts) | Filter::Or(parts) => parts.iter().any(asks_for_ability),
        Filter::Not(inner) => asks_for_ability(inner),
        _ => false,
    }
}

impl Game {
    fn quality_covers(
        &self,
        entry: &ComputedAbility,
        quality: &KeywordQuality,
        holder: &Holder,
        source: Source,
        source_seat: usize,
    ) -> bool {
        let Some(filter) = quality_filter(quality, holder) else {
            return false;
        };
        if asks_for_ability(&filter) {
            return source.is_ability;
        }
        let chooser = entry.granter.or(holder.id).unwrap_or(source.id);
        if let Some(group) = self.battlefield.find(source.id) {
            return self.matches_static_ability_filter(group, &filter, chooser, holder.seat);
        }
        if let Some(state) = self.state_off_battlefield(source, source_seat) {
            return self.state_matches_filter(&state, &filter, Some(chooser), holder.seat);
        }
        self.lki
            .get(source.id)
            .is_some_and(|snap| self.snapshot_matches_filter(snap, &filter, chooser, holder.seat))
    }

    fn state_off_battlefield(&self, source: Source, seat: usize) -> Option<ObjectState> {
        if let Some(state) = source.entering {
            return Some(state.clone());
        }
        let group = self
            .stack
            .find(source.id)
            .or_else(|| self.exile.find(source.id))
            .or_else(|| self.command.find(source.id))
            .or_else(|| {
                self.players.iter().find_map(|player| {
                    player
                        .hand
                        .find(source.id)
                        .or_else(|| player.graveyard.find(source.id))
                        .or_else(|| player.library.find(source.id))
                })
            })?;
        let mut state = group.state.clone();
        if let Some(face) = source.face {
            state.controller = PlayerId(seat);
            state.face_down = false;
            if let Some(def) = self.get_card_def(&state.kind) {
                let index = def.faces.iter().position(|f| f == face);
                state.half_chosen = index.is_some();
                state.current_face = index.unwrap_or(0);
            }
        }
        Some(state)
    }

    fn holds(&self, kind: KeywordId, holder: &Holder, source: Source, source_seat: usize) -> bool {
        holder.entries(kind).any(|(entry, quality)| {
            self.quality_covers(entry, quality, holder, source, source_seat)
        })
    }

    fn source_seat(&self, id: GroupId) -> usize {
        self.battlefield
            .find(id)
            .map(|group| self.effective_controller(group))
            .or_else(|| self.lki.get(id).map(|snap| snap.state.controller.0))
            .unwrap_or(0)
    }

    pub(crate) fn permanent_forbids_target(
        &self,
        group: &Group,
        source: Option<Source>,
        seat: usize,
    ) -> bool {
        self.with_characteristics(group, |chars| {
            if super::is_untargetable_by(&chars.keywords_against(seat), chars.controller != seat) {
                return true;
            }
            let Some(source) = source else {
                return false;
            };
            let holder = Holder::permanent(group.id, chars);
            self.holds(KeywordId::Protection, &holder, source, seat)
                || (chars.controller != seat
                    && !chars.ignores_kind(KeywordId::Hexproof, Some(seat))
                    && self.holds(KeywordId::Hexproof, &holder, source, seat))
        })
    }

    pub(crate) fn player_forbids_target(
        &self,
        player: usize,
        source: Option<Source>,
        seat: usize,
    ) -> bool {
        if super::is_untargetable_by(&self.player_keywords(player), player != seat) {
            return true;
        }
        let Some(source) = source else {
            return false;
        };
        let abilities = self.player_keyword_abilities(player);
        let holder = Holder::player(player, &abilities);
        self.holds(KeywordId::Protection, &holder, source, seat)
            || (player != seat && self.holds(KeywordId::Hexproof, &holder, source, seat))
    }

    pub(crate) fn permanent_protected_from(&self, group: &Group, source: GroupId) -> bool {
        self.permanent_protected_from_source(group, Source::object(source))
    }

    pub(crate) fn permanent_protected_from_source(&self, group: &Group, source: Source) -> bool {
        self.with_characteristics(group, |chars| {
            let holder = Holder::permanent(group.id, chars);
            holder.entries(KeywordId::Protection).next().is_some()
                && self.holds(
                    KeywordId::Protection,
                    &holder,
                    source,
                    self.source_seat(source.id),
                )
        })
    }

    pub(crate) fn player_protected_from(&self, player: usize, source: GroupId) -> bool {
        self.player_protected_from_source(player, Source::object(source))
    }

    pub(crate) fn player_protected_from_source(&self, player: usize, source: Source) -> bool {
        let abilities = self.player_keyword_abilities(player);
        !abilities.is_empty()
            && self.holds(
                KeywordId::Protection,
                &Holder::player(player, &abilities),
                source,
                self.source_seat(source.id),
            )
    }

    pub(crate) fn protection_prevents_damage(&self, target: TargetChoice, source: GroupId) -> bool {
        match target {
            TargetChoice::Skipped => false,
            TargetChoice::Player(seat) => self.player_protected_from(seat.0, source),
            TargetChoice::Object(id) => self
                .battlefield
                .find(id)
                .is_some_and(|group| self.permanent_protected_from(group, source)),
        }
    }

    pub(crate) fn has_protection(&self, target: TargetChoice) -> bool {
        match target {
            TargetChoice::Skipped => false,
            TargetChoice::Player(seat) => {
                let abilities = self.player_keyword_abilities(seat.0);
                Holder::player(seat.0, &abilities)
                    .entries(KeywordId::Protection)
                    .next()
                    .is_some()
            }
            TargetChoice::Object(id) => self.battlefield.find(id).is_some_and(|group| {
                self.with_characteristics(group, |chars| {
                    Holder::permanent(group.id, chars)
                        .entries(KeywordId::Protection)
                        .next()
                        .is_some()
                })
            }),
        }
    }

    pub(crate) fn protection_detaches(&self, host: &Group, attachment: &Group) -> bool {
        self.with_characteristics(host, |chars| {
            let holder = Holder::permanent(host.id, chars);
            let source = Source::object(attachment.id);
            holder
                .entries(KeywordId::Protection)
                .any(|(entry, quality)| {
                    self.quality_covers(entry, quality, &holder, source, holder.seat)
                        && !self.keeps_attachment(entry, attachment)
                })
        })
    }

    fn keeps_attachment(&self, entry: &ComputedAbility, attachment: &Group) -> bool {
        match entry.keeps_attachment {
            None => false,
            Some(ProtectionKeep::SelfAura) => entry.granter == Some(attachment.id),
            Some(ProtectionKeep::AllAuras) => self.with_characteristics(attachment, |c| {
                c.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Aura"))
            }),
            Some(ProtectionKeep::AlreadyAttachedControlled) => {
                let Some(granter) = entry.granter.and_then(|id| self.battlefield.find(id)) else {
                    return false;
                };
                entry.granter == Some(attachment.id)
                    || (self.effective_controller(attachment) == self.effective_controller(granter)
                        && attachment.timestamps.object < granter.timestamps.object)
            }
        }
    }
}
