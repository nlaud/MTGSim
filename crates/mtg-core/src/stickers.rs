//! Stickers (rule 123): choosing a sticker, the permanent it goes on and, for a name sticker,
//! where its word goes in the name.

use crate::decision::{Decision, DecisionError, DecisionRequest, StickerOption};
use crate::game::Game;
use crate::object::{GroupId, PlacedSticker};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::Filter;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::sticker::{
    StickerClass, StickerDef, StickerKind, StickerStat, letter_count, unique_vowels,
};

/// A sticker choice that is half way: the sticker is chosen and the permanent is not, or the
/// permanent is chosen and a name sticker waits for its position.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingSticker {
    pub seat: usize,
    pub filter: Filter,
    pub sticker: Option<StickerDef>,
    pub object: Option<GroupId>,
}

impl Game {
    /// A number read from stickers (rules 123.6d, 123.6e and 123.8a). The word counts belong
    /// to the sticker the ability just put on a permanent; the totals cover the power and
    /// toughness stickers on the permanents the controller controls.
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

    /// Whether a sticker is on any object its player owns (rule 123.3).
    fn sticker_in_use(&self, seat: usize, id: u32) -> bool {
        let has = |g: &crate::object::Group| {
            g.state.owner.0 == seat && g.state.stickers.iter().any(|p| p.sticker.id == id)
        };
        self.battlefield.groups.iter().any(has)
            || self
                .players
                .iter()
                .any(|p| p.graveyard.runs.iter().any(has))
            || self.exile.groups.iter().any(has)
    }

    fn tickets_of(&self, seat: usize) -> Qty {
        self.players[seat]
            .counters
            .get(&CounterKind::Ticket)
            .cloned()
            .unwrap_or(Qty::ZERO)
    }

    /// The stickers of the player that fit and are not on an object yet.
    fn sticker_options(&self, seat: usize, class: StickerClass) -> Vec<StickerOption> {
        let tickets = self.tickets_of(seat);
        self.players[seat]
            .sticker_sheet
            .iter()
            .filter(|s| class.fits(&s.kind) && !self.sticker_in_use(seat, s.id))
            .map(|s| StickerOption {
                sticker: s.clone(),
                affordable: tickets >= Qty::from(i64::from(s.ticket_cost)),
            })
            .collect()
    }

    /// The permanents the player owns that match the filter (rule 123.3b).
    fn sticker_candidates(&self, seat: usize, filter: &Filter) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                g.state.owner.0 == seat && self.state_matches_filter(&g.state, filter, seat)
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

    /// Asks the player which sticker to use, when one can be put on a permanent.
    pub(crate) fn sticker_choice(&mut self, seat: usize, class: StickerClass, filter: &Filter) {
        let options = self.sticker_options(seat, class);
        if !options.iter().any(|o| o.affordable) || self.sticker_candidates(seat, filter).is_empty()
        {
            return;
        }
        self.pending_sticker = Some(PendingSticker {
            seat,
            filter: filter.clone(),
            sticker: None,
            object: None,
        });
        self.pending_request = Some(DecisionRequest::ChooseSticker { seat, options });
    }

    pub(crate) fn apply_choose_sticker(&mut self, sticker: u32) -> Result<(), DecisionError> {
        let (Some(DecisionRequest::ChooseSticker { seat, options }), Some(mut pending)) =
            (self.pending_request.clone(), self.pending_sticker.clone())
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseSticker".to_string(),
            ));
        };
        let chosen = options
            .iter()
            .find(|o| o.sticker.id == sticker && o.affordable)
            .ok_or_else(|| DecisionError::InvalidDecision("That sticker can't be chosen".into()))?;
        self.decision_log.push(Decision::ChooseSticker { sticker });
        let candidates = self.sticker_candidates(seat, &pending.filter);
        pending.sticker = Some(chosen.sticker.clone());
        self.pending_sticker = Some(pending);
        self.pending_request = Some(DecisionRequest::ChooseStickerTarget {
            seat,
            sticker: chosen.sticker.clone(),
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
        // The owner pays the ticket cost as the sticker goes on (rule 123.3c).
        if sticker.ticket_cost > 0 {
            let left = &self.tickets_of(seat) - &Qty::from(i64::from(sticker.ticket_cost));
            self.players[seat]
                .counters
                .insert(CounterKind::Ticket, left);
        }
        // A name sticker asks where its word goes when the name has several words.
        if let StickerKind::Name(word) = &sticker.kind {
            let name = self
                .battlefield
                .find(target)
                .map(|g| self.compute_characteristics(g).name.clone())
                .unwrap_or_default();
            let words: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
            if words.len() > 1 {
                let names = (0..=words.len())
                    .map(|i| {
                        let mut all = words.clone();
                        all.insert(i, word);
                        all.join(" ")
                    })
                    .collect();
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
            let position = words.len();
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
            sticker,
            object,
            names,
            ..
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
        self.place_sticker(object, sticker, position);
        self.finish_sticker_choice();
        Ok(())
    }

    fn place_sticker(&mut self, target: GroupId, sticker: StickerDef, position: usize) {
        if let Some(pending) = self.pending_resolution.as_mut() {
            pending.context.last_sticker = Some(sticker.clone());
        }
        self.modify_battlefield_state(target, &Qty::ONE, |state| {
            state.stickers.push(PlacedSticker { sticker, position });
        });
        self.bump_characteristics_generation();
    }

    /// The sticker is on its permanent: the spell or ability that asked goes on.
    fn finish_sticker_choice(&mut self) {
        self.pending_sticker = None;
        self.pending_request = None;
        if self.pending_cast.is_none() && self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
            if self.pending_request.is_none() && self.pending_resolution.is_none() {
                self.collect_triggers();
                if let Some(req) = self.process_pending_triggers_apnap() {
                    self.pending_request = Some(req);
                }
                self.priority_player = Some(self.active_player);
            }
        }
    }
}

/// The sticker sheet the table gives every player of a game started from decks.
pub fn default_sticker_sheet() -> Vec<String> {
    mtg_ir::sticker::DEFAULT_STICKER_SHEET
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}
