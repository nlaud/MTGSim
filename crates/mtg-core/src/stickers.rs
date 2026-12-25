use crate::decision::{Decision, DecisionError, DecisionRequest, FaceOption, StickerOption};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState, PlacedSticker};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::sticker::{
    StickerClass, StickerDef, StickerKind, StickerStat, letter_count, unique_vowels,
};

#[derive(Clone, Debug, PartialEq)]
pub struct PendingSticker {
    pub seat: usize,
    pub filter: Filter,
    pub source: GroupId,
    pub sticker: Option<StickerDef>,
    pub object: Option<GroupId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KickerSticker {
    pub choosing_place_of: Option<StickerDef>,
    pub placed: Option<PlacedSticker>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StickerKeeper {
    pub owner: usize,
    pub zone: ZoneId,
    pub cards: Vec<String>,
    pub stickers: Vec<PlacedSticker>,
    pub asking: bool,
}

impl Game {
    pub(crate) fn hold_stickers(&mut self, keeper: StickerKeeper) {
        let Some(first) = keeper.cards.first() else {
            return;
        };
        if keeper.cards.iter().all(|card| card == first) {
            self.give_stickers(keeper.zone, &first.clone(), keeper.stickers);
        } else {
            self.pending_sticker_keepers.push(keeper);
        }
    }

    pub(crate) fn ask_sticker_keeper(&mut self) -> Option<DecisionRequest> {
        let keeper = self.pending_sticker_keepers.first()?;
        let mut options: Vec<FaceOption> = Vec::new();
        for (index, card) in keeper.cards.iter().enumerate() {
            let name = self
                .catalog
                .peek(card)
                .map_or_else(|| card.clone(), |def| def.name.clone());
            if options.iter().all(|o| o.name != name) {
                options.push(FaceOption {
                    face_index: index,
                    name,
                    mana_cost: None,
                    is_land: false,
                    is_fused: false,
                    is_prototyped: false,
                    keyword_cast: None,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: true,
                    cost_now: None,
                    unaffordable: false,
                });
            }
        }
        let seat = keeper.owner;
        self.pending_sticker_keepers[0].asking = true;
        Some(DecisionRequest::ChooseFace {
            seat,
            spell_group_id: GroupId(0),
            options,
            cancellable: false,
        })
    }

    pub(crate) fn apply_sticker_keeper_choice(
        &mut self,
        choice_index: usize,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseFace { options, .. }) = &self.pending_request else {
            return Err(DecisionError::InvalidDecision(
                "No sticker choice is pending".to_string(),
            ));
        };
        let index = options
            .get(choice_index)
            .map(|o| o.face_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Choice out of bounds".to_string()))?;
        let keeper = self.pending_sticker_keepers.remove(0);
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        self.give_stickers(keeper.zone, &keeper.cards[index], keeper.stickers);
        self.pending_request = None;
        if let Some(request) = self.advance_arrangements() {
            self.pending_request = Some(request);
        } else if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    fn give_stickers(&mut self, zone: ZoneId, card: &str, stickers: Vec<PlacedSticker>) {
        let is_card =
            |state: &ObjectState| matches!(&state.kind, ObjectKind::Card(id) if id == card);
        let waiting = self
            .pending_arrangements
            .iter_mut()
            .filter(|job| job.zone == zone && zone != ZoneId::Exile)
            .flat_map(|job| job.placed.iter_mut().chain(job.remaining.iter_mut()))
            .find(|(_, state)| is_card(state));
        if let Some((_, state)) = waiting {
            state.stickers = stickers;
            return;
        }
        match zone {
            ZoneId::Graveyard(seat) => {
                let spare = self.gen_group_id();
                self.players[seat]
                    .graveyard
                    .split_and_modify_first(is_card, spare, |state| {
                        state.stickers = stickers;
                    });
            }
            ZoneId::Exile | ZoneId::Command => {
                let spare = self.gen_group_id();
                let pile = if zone == ZoneId::Exile {
                    &mut self.exile
                } else {
                    &mut self.command
                };
                let Some(id) = pile
                    .groups
                    .iter()
                    .rev()
                    .find(|g| is_card(&g.state))
                    .map(|g| g.id)
                else {
                    return;
                };
                pile.modify_state(id, &Qty::ONE, |state| state.stickers = stickers, spare);
            }
            ZoneId::Battlefield | ZoneId::Stack | ZoneId::Hand(_) | ZoneId::Library(_) => {}
        }
    }

    pub(crate) fn sticker_stat(&self, stat: StickerStat, context: &ResolutionContext) -> Qty {
        let word = |s: &Option<StickerDef>| match s.as_ref().map(|s| &s.kind) {
            Some(StickerKind::Name(w)) => w.clone(),
            _ => String::new(),
        };
        let controller = self.context_controller(context);
        let total = |toughness: bool| -> i64 {
            self.battlefield
                .groups
                .iter()
                .filter(|g| g.state.controller.0 == controller)
                .flat_map(|g| g.state.stickers.iter())
                .filter_map(|p| match p.sticker.kind {
                    StickerKind::PowerToughness(power, tough) => {
                        Some(i64::from(if toughness { tough } else { power }))
                    }
                    _ => None,
                })
                .sum()
        };
        match stat {
            StickerStat::UniqueVowels => {
                Qty::from(unique_vowels(&word(&context.last_sticker)) as i64)
            }
            StickerStat::Letters => Qty::from(letter_count(&word(&context.last_sticker)) as i64),
            StickerStat::TotalPower => Qty::from(total(false)),
            StickerStat::TotalToughness => Qty::from(total(true)),
        }
    }

    fn sticker_in_use(&self, seat: usize, id: u32) -> bool {
        let has = |g: &crate::object::Group| {
            g.state.owner.0 == seat && g.state.stickers.iter().any(|p| p.sticker.id == id)
        };
        self.battlefield.groups.iter().any(has)
            || self.stack.iter_top_to_bottom().any(has)
            || self
                .players
                .iter()
                .any(|p| p.graveyard.iter_top_to_bottom().any(has))
            || self.exile.groups.iter().any(has)
    }

    fn tickets_of(&self, seat: usize) -> Qty {
        self.players[seat]
            .counters
            .get(&CounterKind::Ticket)
            .cloned()
            .unwrap_or(Qty::ZERO)
    }

    fn sticker_options(
        &self,
        seat: usize,
        class: StickerClass,
        tickets: &Qty,
    ) -> Vec<StickerOption> {
        self.players[seat]
            .sticker_sheet
            .iter()
            .filter(|s| class.fits(&s.kind) && !self.sticker_in_use(seat, s.id))
            .map(|s| StickerOption {
                sticker: s.clone(),
                affordable: *tickets >= Qty::from(i64::from(s.ticket_cost)),
            })
            .collect()
    }

    fn sticker_candidates(&self, seat: usize, filter: &Filter, source: GroupId) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                g.state.owner.0 == seat
                    && self.state_matches_filter(&g.state, filter, Some(source), seat)
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn action_put_sticker(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::PutSticker { class, filter } = eff else {
            return;
        };
        context
            .queued_choices
            .push(crate::queued_choices::QueuedChoice::Sticker {
                seat: controller,
                class: *class,
                filter: filter.clone(),
            });
        self.run_queued_choices(context);
    }

    pub(crate) fn sticker_choice(
        &mut self,
        seat: usize,
        class: StickerClass,
        filter: &Filter,
        source: GroupId,
    ) {
        let options = self.sticker_options(seat, class, &self.tickets_of(seat));
        if !options.iter().any(|o| o.affordable)
            || self.sticker_candidates(seat, filter, source).is_empty()
        {
            return;
        }
        self.pending_sticker = Some(PendingSticker {
            seat,
            filter: filter.clone(),
            source,
            sticker: None,
            object: None,
        });
        self.pending_request = Some(DecisionRequest::ChooseSticker {
            seat,
            options,
            may_decline: false,
        });
    }

    pub(crate) fn kicker_sticker_request(
        &mut self,
        seat: usize,
        owner: usize,
    ) -> Option<DecisionRequest> {
        let pending = self.pending_cast.as_ref()?;
        if pending.kicker_sticker.is_some()
            || !pending
                .optional
                .iter()
                .flatten()
                .any(|paid| paid.keyword == KeywordId::StickerKicker)
        {
            return None;
        }
        let tickets = &self.tickets_of(seat) + &Qty::ONE;
        let options = self.sticker_options(seat, StickerClass::Any, &tickets);
        if owner == seat && options.iter().any(|option| option.affordable) {
            return Some(DecisionRequest::ChooseSticker {
                seat,
                options,
                may_decline: true,
            });
        }
        self.pending_cast.as_mut()?.kicker_sticker = Some(KickerSticker::default());
        None
    }

    fn choose_kicker_sticker(
        &mut self,
        seat: usize,
        chosen: Option<StickerDef>,
    ) -> Result<(), DecisionError> {
        let name = self
            .pending_cast
            .as_ref()
            .and_then(|pending| self.spell_card_id(seat, pending.spell_group_id))
            .and_then(|card| {
                let def = self.catalog.peek(&card)?;
                let face = self
                    .pending_cast
                    .as_ref()
                    .map(|pending| Self::cast_active_face(def, pending))?;
                Some((face.name.clone(), def.name.clone()))
            })
            .map(|(face, card)| if face.is_empty() { card } else { face })
            .unwrap_or_default();
        let names = match chosen.as_ref().map(|sticker| &sticker.kind) {
            Some(StickerKind::Name(word)) => names_with_word(&name, word),
            _ => Vec::new(),
        };
        let Some(pending) = self.pending_cast.as_mut() else {
            return Ok(());
        };
        if let Some(sticker) = chosen.clone().filter(|_| names.len() > 1) {
            pending.kicker_sticker = Some(KickerSticker {
                choosing_place_of: chosen,
                placed: None,
            });
            self.pending_request = Some(DecisionRequest::ChooseStickerPosition {
                seat,
                sticker,
                object: pending.spell_group_id,
                names,
            });
            return Ok(());
        }
        pending.kicker_sticker = Some(KickerSticker {
            choosing_place_of: None,
            placed: chosen.map(|sticker| unstamped(sticker, names.len().saturating_sub(1))),
        });
        let outcome = self.advance_cast(seat)?;
        self.store_decision_outcome(outcome);
        Ok(())
    }

    pub(crate) fn pay_kicker_sticker(&mut self, seat: usize) {
        let Some(kicker) = self
            .pending_cast
            .as_ref()
            .and_then(|pending| pending.kicker_sticker.as_ref())
        else {
            return;
        };
        let ticket_cost = kicker
            .placed
            .as_ref()
            .map_or(0, |placed| placed.sticker.ticket_cost);
        self.give_player_counters(seat, CounterKind::Ticket, &Qty::ONE);
        self.spend_tickets(seat, ticket_cost);
    }

    fn spend_tickets(&mut self, seat: usize, ticket_cost: u32) {
        if ticket_cost > 0 {
            let left = &self.tickets_of(seat) - &Qty::from(i64::from(ticket_cost));
            self.players[seat]
                .counters
                .insert(CounterKind::Ticket, left);
        }
    }

    pub(crate) fn apply_choose_sticker(
        &mut self,
        sticker: Option<u32>,
    ) -> Result<(), DecisionError> {
        if let Some(DecisionRequest::ChooseSticker {
            seat,
            options,
            may_decline: true,
        }) = self.pending_request.clone()
        {
            let chosen = match sticker {
                Some(id) => Some(affordable_sticker(&options, id)?),
                None => None,
            };
            self.decision_log.push(Decision::ChooseSticker { sticker });
            return self.choose_kicker_sticker(seat, chosen);
        }
        let (Some(DecisionRequest::ChooseSticker { seat, options, .. }), Some(mut pending)) =
            (self.pending_request.clone(), self.pending_sticker.clone())
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseSticker".to_string(),
            ));
        };
        let chosen = affordable_sticker(&options, sticker.unwrap_or_default())?;
        self.decision_log.push(Decision::ChooseSticker { sticker });
        let candidates = self.sticker_candidates(seat, &pending.filter, pending.source);
        pending.sticker = Some(chosen.clone());
        self.pending_sticker = Some(pending);
        self.pending_request = Some(DecisionRequest::ChooseStickerTarget {
            seat,
            sticker: chosen,
            candidates,
        });
        Ok(())
    }

    pub(crate) fn apply_choose_sticker_target(
        &mut self,
        target: GroupId,
    ) -> Result<(), DecisionError> {
        let (
            Some(DecisionRequest::ChooseStickerTarget {
                seat,
                sticker,
                candidates,
            }),
            Some(mut pending),
        ) = (self.pending_request.clone(), self.pending_sticker.clone())
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseStickerTarget".to_string(),
            ));
        };
        if !candidates.contains(&target) {
            return Err(DecisionError::InvalidDecision(
                "The sticker can't go on that permanent".to_string(),
            ));
        }
        self.decision_log
            .push(Decision::ChooseStickerTarget { target });
        self.spend_tickets(seat, sticker.ticket_cost);
        if let StickerKind::Name(word) = &sticker.kind {
            let name = self
                .battlefield
                .find(target)
                .map(|g| self.compute_characteristics(g).name.clone())
                .unwrap_or_default();
            let names = names_with_word(&name, word);
            if names.len() > 1 {
                pending.object = Some(target);
                self.pending_sticker = Some(pending);
                self.pending_request = Some(DecisionRequest::ChooseStickerPosition {
                    seat,
                    sticker,
                    object: target,
                    names,
                });
                return Ok(());
            }
            let position = names.len() - 1;
            self.place_sticker(target, sticker, position);
        } else {
            self.place_sticker(target, sticker, 0);
        }
        self.finish_sticker_choice();
        Ok(())
    }

    pub(crate) fn apply_choose_sticker_position(
        &mut self,
        position: usize,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseStickerPosition {
            seat,
            sticker,
            object,
            names,
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseStickerPosition".to_string(),
            ));
        };
        if position >= names.len() {
            return Err(DecisionError::InvalidDecision(
                "Position out of bounds".to_string(),
            ));
        }
        self.decision_log
            .push(Decision::ChooseStickerPosition { position });
        if let Some(pending) = self.pending_cast.as_mut()
            && let Some(kicker) = pending.kicker_sticker.as_mut()
            && kicker.choosing_place_of.take().is_some()
        {
            kicker.placed = Some(unstamped(sticker, position));
            let outcome = self.advance_cast(seat)?;
            self.store_decision_outcome(outcome);
            return Ok(());
        }
        self.place_sticker(object, sticker, position);
        self.finish_sticker_choice();
        Ok(())
    }

    fn place_sticker(&mut self, target: GroupId, sticker: StickerDef, position: usize) {
        if let Some(pending) = self.pending_resolution.as_mut() {
            pending.context.last_sticker = Some(sticker.clone());
        }
        self.modify_battlefield_state(target, &Qty::ONE, |state| {
            state.stickers.push(unstamped(sticker, position));
        });
        self.bump_characteristics_generation();
    }

    fn finish_sticker_choice(&mut self) {
        self.pending_sticker = None;
        self.pending_request = None;
        self.resume_resolution_after_choice();
    }
}

const fn unstamped(sticker: StickerDef, position: usize) -> PlacedSticker {
    PlacedSticker {
        sticker,
        position,
        stamp: crate::object::Stamp::UNSTAMPED,
    }
}

fn affordable_sticker(options: &[StickerOption], id: u32) -> Result<StickerDef, DecisionError> {
    options
        .iter()
        .find(|option| option.sticker.id == id && option.affordable)
        .map(|option| option.sticker.clone())
        .ok_or_else(|| DecisionError::InvalidDecision("That sticker can't be chosen".into()))
}

fn names_with_word(name: &str, word: &str) -> Vec<String> {
    let words = name.split(' ').filter(|w| !w.is_empty()).count();
    (0..=words)
        .map(|position| {
            let mut name = name.to_string();
            add_name_word(&mut name, word, position);
            name
        })
        .collect()
}

pub(crate) fn add_name_sticker(name: &mut String, placed: &PlacedSticker) {
    if let StickerKind::Name(word) = &placed.sticker.kind {
        add_name_word(name, word, placed.position);
    }
}

pub(crate) fn add_name_word(name: &mut String, word: &str, position: usize) {
    let mut words: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
    words.insert(position.min(words.len()), word);
    *name = words.join(" ");
}

pub fn default_sticker_sheet() -> Vec<String> {
    mtg_ir::sticker::DEFAULT_STICKER_SHEET
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}
