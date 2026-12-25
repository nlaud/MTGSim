use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

impl Game {
    pub(crate) fn action_shuffle(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Shuffle { player, optional } = eff else {
            return;
        };
        let seats = self.eval_context_player(player, controller, context);
        if *optional {
            self.ask_to_shuffle(seats, context);
            return;
        }
        for seat in seats {
            self.shuffle_library_preserving_new_objects(seat);
        }
    }

    fn ask_to_shuffle(&mut self, seats: Vec<usize>, context: &mut ResolutionContext) {
        let Some(&seat) = seats.first() else {
            return;
        };
        let asker = self.stack_group_asker(context.source);
        self.pending_request = Some(DecisionRequest::ChooseOptional {
            seat,
            ability: context.source,
            source_name: asker.source_name,
            text: "Shuffle your library?".to_string(),
            skips_step: false,
        });
        context.pending = Some(PendingResolutionChoice::MayShuffle(seats));
    }

    pub(crate) fn answer_may_shuffle(&mut self, mut seats: Vec<usize>, accept: bool) {
        let seat = seats.remove(0);
        if accept {
            self.shuffle_library_preserving_new_objects(seat);
        }
        if let Some(mut res) = self.pending_resolution.take() {
            self.ask_to_shuffle(seats, &mut res.context);
            self.pending_resolution = Some(res);
        }
    }

    pub(crate) fn action_shuffle_into_library(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::ShuffleIntoLibrary { objects, library } = eff else {
            return;
        };
        let mut seats = self.eval_context_player(library, controller, context);
        let cards: Vec<GroupId> = match objects {
            Affected::Ref(ObjRef::Source) => self.source_to_shuffle(context).into_iter().collect(),
            Affected::Target(_) => context
                .current_targets
                .iter()
                .filter_map(|t| match t {
                    TargetChoice::Object(gid) => Some(*gid),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        for gid in cards {
            let Some((from, owner)) = self.shuffle_card_zone(gid) else {
                continue;
            };
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from,
                to: ZoneId::Library(owner),
                qty: Qty::ONE,
            });
            if let Some((zone @ ZoneId::Library(seat), landed)) = self.lki.moved_to(gid)
                && let Some(group) = self.players[seat].library.find(landed)
            {
                let state = group.state.clone();
                self.lki.record(landed, state, zone);
            }
            if !seats.contains(&owner) {
                seats.push(owner);
            }
        }
        for seat in seats {
            self.shuffle_library_preserving_new_objects(seat);
        }
    }

    fn source_to_shuffle(&self, context: &ResolutionContext) -> Option<GroupId> {
        if self.battlefield.find(context.source).is_some() {
            return Some(context.source);
        }
        let snapshot = context.source_snapshot.as_ref()?;
        match self.lki.moved_to(snapshot.old_group_id)? {
            (ZoneId::Graveyard(_), gid) => Some(gid),
            _ => None,
        }
    }

    fn shuffle_card_zone(&self, gid: GroupId) -> Option<(ZoneId, usize)> {
        if let Some(g) = self.battlefield.find(gid) {
            return Some((ZoneId::Battlefield, g.state.owner.0));
        }
        self.players.iter().find_map(|p| {
            p.graveyard
                .find(gid)
                .map(|g| (ZoneId::Graveyard(p.seat), g.state.owner.0))
        })
    }
}
