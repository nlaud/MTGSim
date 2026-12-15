use crate::game::Game;
use crate::object::{GroupId, MeldInfo, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::effect::Effect;

impl Game {
    fn owned_and_controlled_named(
        &self,
        seat: usize,
        name: &str,
        except: GroupId,
    ) -> Option<GroupId> {
        self.battlefield
            .groups
            .iter()
            .find(|g| {
                g.id != except
                    && g.state.owner.0 == seat
                    && self.effective_controller(g) == seat
                    && g.state.melded.is_none()
                    && matches!(g.state.kind, ObjectKind::Card(_))
                    && self
                        .get_card_def(&g.state.kind)
                        .is_some_and(|d| d.name.eq_ignore_ascii_case(name))
            })
            .map(|g| g.id)
    }

    pub(crate) fn meld_partner(
        &self,
        seat: usize,
        source: GroupId,
        partner: &str,
    ) -> Option<GroupId> {
        let group = self.battlefield.find(source)?;
        if group.state.owner.0 != seat
            || self.effective_controller(group) != seat
            || group.state.melded.is_some()
        {
            return None;
        }
        self.owned_and_controlled_named(seat, partner, source)
    }

    pub(crate) fn action_meld(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::Meld { partner, into } = eff else {
            return;
        };
        let source = context.source_permanent();
        let Some(partner_gid) = self.meld_partner(controller, source, partner) else {
            return;
        };
        let Some(ObjectKind::Card(source_card)) =
            self.battlefield.find(source).map(|g| g.state.kind.clone())
        else {
            return;
        };
        let Some(ObjectKind::Card(partner_card)) = self
            .battlefield
            .find(partner_gid)
            .map(|g| g.state.kind.clone())
        else {
            return;
        };
        let Some(result) = self.catalog.get_by_name(into).map(|d| d.card_id) else {
            return;
        };
        for gid in [source, partner_gid] {
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                qty: Qty::ONE,
            });
        }
        let find_exiled = |game: &Game, card: &str| {
            game.exile
                .groups
                .iter()
                .rev()
                .find(|g| {
                    g.state.owner.0 == controller
                        && matches!(&g.state.kind, ObjectKind::Card(c) if c == card)
                })
                .map(|g| g.id)
        };
        let (Some(front), Some(back)) = (
            find_exiled(self, &source_card),
            find_exiled(self, &partner_card),
        ) else {
            return;
        };
        let other_stickers = self
            .exile
            .find(back)
            .map(|g| g.state.stickers.clone())
            .unwrap_or_default();
        let other_commander = self
            .exile
            .groups
            .iter()
            .find(|g| g.id == back)
            .and_then(|g| g.state.commander);
        self.exile.groups.retain(|g| g.id != back);
        if let Some(group) = self.exile.groups.iter_mut().find(|g| g.id == front) {
            group.state.add_stickers(other_stickers);
            group.state.melded = Some(MeldInfo {
                other: partner_card,
                result,
                other_commander,
            });
        }
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: None,
            object: front,
            from: ZoneId::Exile,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
    }

    pub(crate) fn place_meld_partner(&mut self, info: &MeldInfo, owner: usize, to: ZoneId) {
        let mut state = ObjectState::new_card(info.other.clone(), crate::object::PlayerId(owner));
        state.commander = info.other_commander;
        let gid = self.gen_group_id();
        match to {
            ZoneId::Graveyard(s) => {
                self.players[s]
                    .graveyard
                    .push_top(crate::object::Group::new(gid, Qty::ONE, state));
            }
            ZoneId::Hand(s) => {
                self.players[s]
                    .hand
                    .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
            }
            ZoneId::Library(s) => {
                self.players[s]
                    .library
                    .push_top(crate::object::Group::new(gid, Qty::ONE, state));
            }
            ZoneId::Exile => {
                self.exile
                    .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
            }
            ZoneId::Command => {
                self.command
                    .insert(state, Qty::ONE, crate::PilePin::Unpinned, gid);
            }
            ZoneId::Battlefield | ZoneId::Stack => {}
        }
    }
}
