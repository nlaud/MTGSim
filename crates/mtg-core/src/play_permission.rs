use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::PlayWindow;
use mtg_ir::effect::Affected;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlayPermit {
    pub given_on_turn: u32,
    pub window: PlayWindow,
}

impl PlayPermit {
    fn ends_with(self, turn: u32, players_own_turn: bool) -> bool {
        match self.window {
            PlayWindow::ThisTurn => true,
            PlayWindow::WhileExiled => false,
            PlayWindow::YourNextTurn => players_own_turn && turn > self.given_on_turn,
        }
    }
}

impl ObjectState {
    pub(crate) fn may_be_played_by(&self, seat: usize) -> bool {
        self.may_play.is_some() && self.may_cast_by == Some(seat)
    }

    fn end_play_permit(&mut self) {
        self.may_play = None;
        self.may_cast_by = None;
    }
}

impl Game {
    pub(crate) fn give_play_permit(
        &mut self,
        target: &Affected,
        window: PlayWindow,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let permit = PlayPermit {
            given_on_turn: self.turn_number,
            window,
        };
        let allow = |state: &mut ObjectState| {
            state.may_cast_by = Some(controller);
            state.may_play = Some(permit);
        };
        for (card, qty) in self.exiled_cards(target, context) {
            self.modify_exiled(card, &qty, allow);
        }
        for card in self.milled_cards(target, context) {
            let spare = self.gen_group_id();
            if let Some(ZoneId::Graveyard(owner)) = self.zone_of(card) {
                self.players[owner]
                    .graveyard
                    .split_first_and_modify(card, spare, allow);
            }
        }
    }

    fn milled_cards(&self, target: &Affected, context: &ResolutionContext) -> Vec<GroupId> {
        let Affected::Ref(result) = target else {
            return Vec::new();
        };
        context
            .result_objects(result)
            .iter()
            .filter(|item| matches!(item.snapshot.zone, ZoneId::Graveyard(_)))
            .map(|item| item.group_id)
            .collect()
    }

    pub(crate) fn end_play_permits(&mut self) {
        let turn = self.turn_number;
        let active = self.active_player;
        let ended = |state: &ObjectState| {
            state
                .may_play
                .is_some_and(|permit| permit.ends_with(turn, state.may_cast_by == Some(active)))
        };
        let exiled = self.exile.groups.iter_mut();
        let in_graveyards = self
            .players
            .iter_mut()
            .flat_map(|player| player.graveyard.iter_top_to_bottom_mut());
        for card in exiled.chain(in_graveyards) {
            if ended(&card.state) {
                card.state.end_play_permit();
            }
        }
        self.exile.merge_equal_unpinned();
    }

    pub(crate) fn lands_playable_outside_hand(&self, seat: usize) -> Vec<GroupId> {
        let mut lands: Vec<GroupId> = self.players[seat]
            .graveyard
            .iter_top_to_bottom()
            .filter(|card| {
                let ObjectKind::Card(card_id) = &card.state.kind else {
                    return false;
                };
                self.catalog.peek(card_id).is_some_and(|def| {
                    def.is_land()
                        && (self.may_play_land_from_graveyard(seat, card_id, &def.face)
                            || self.may_play_land_with_mayhem(card))
                }) || self.is_permitted_land(seat, card)
            })
            .map(|card| card.id)
            .collect();
        lands.extend(
            self.exile
                .groups
                .iter()
                .filter(|card| self.is_permitted_land(seat, card))
                .map(|card| card.id),
        );
        lands
    }

    fn is_permitted_land(&self, seat: usize, card: &Group) -> bool {
        card.state.may_be_played_by(seat)
            && matches!(&card.state.kind, ObjectKind::Card(card_id)
                if self.catalog.peek(card_id).is_some_and(|def| def.is_land()
                    || def.layout == mtg_ir::CardLayout::ModalDfc
                        && def.faces.iter().any(mtg_ir::CardFace::is_land)))
    }
}
