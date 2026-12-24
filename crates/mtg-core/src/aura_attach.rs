use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::keywords::Source;
use crate::keywords::keyword_abilities;
use crate::object::{Group, GroupId, PlayerId};
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::Filter;
use mtg_ir::keyword::{KeywordId, KeywordQuality};

impl Game {
    pub(crate) fn enchant_filter_of(&self, group: &Group) -> Option<Filter> {
        self.with_characteristics(group, |c| c.enchant.as_deref().cloned())
    }

    pub(crate) fn enchants_players(&self, group: &Group) -> bool {
        self.with_characteristics(group, |c| {
            keyword_abilities(&c.abilities, KeywordId::Enchant)
                .next()
                .is_some()
        })
    }

    pub(crate) fn can_enchant_player(&self, aura: &Group, seat: usize) -> bool {
        let controller = self.effective_controller(aura);
        let allowed = self.with_characteristics(aura, |c| {
            let mut enchants = keyword_abilities(&c.abilities, KeywordId::Enchant).peekable();
            enchants.peek().is_some()
                && c.enchant.is_none()
                && enchants
                    .all(|ka| ka.quality != Some(KeywordQuality::Opponents) || seat != controller)
        });
        allowed
            && self.players.get(seat).is_some_and(|p| !p.lost)
            && !self.player_protected_from_source(seat, Source::entering(aura))
    }

    pub(crate) fn card_must_stay_off_the_battlefield(&self, card: &Group) -> bool {
        self.card_cannot_enter_battlefield(&card.state)
            || self.card_would_enchant_nothing(card, card.state.controller.0)
    }

    pub(crate) fn card_would_enchant_nothing(&self, card: &Group, seat: usize) -> bool {
        let mut entering = card.clone();
        entering.state.become_new_object();
        entering.state.controller = PlayerId(seat);
        self.aura_would_enchant_nothing(&entering)
    }

    pub(crate) fn stays_as_an_aura_without_a_host(
        &self,
        card: GroupId,
        from: ZoneId,
        under: Option<usize>,
    ) -> bool {
        let card = match from {
            ZoneId::Hand(seat) => self.players[seat].hand.find(card),
            ZoneId::Graveyard(seat) => self.players[seat].graveyard.find(card),
            ZoneId::Library(seat) => self.players[seat].library.find(card),
            ZoneId::Exile => self.exile.find(card),
            ZoneId::Command => self.command.find(card),
            ZoneId::Stack | ZoneId::Battlefield => None,
        };
        card.is_some_and(|group| {
            self.card_would_enchant_nothing(group, under.unwrap_or(group.state.controller.0))
        })
    }

    pub(crate) fn aura_would_enchant_nothing(&self, aura: &Group) -> bool {
        let is_aura = self.with_characteristics(aura, |c| {
            c.subtypes.iter().any(|s| s == "Aura")
                && !c
                    .card_types
                    .contains(&mtg_ir::card_type::CardType::Creature)
        });
        if !is_aura {
            return false;
        }
        if let Some(filter) = self.enchant_filter_of(aura) {
            let controller = aura.state.controller.0;
            return !self.battlefield.groups.iter().any(|host| {
                self.matches_filter_static(host, &filter, controller)
                    && !self.permanent_protected_from_source(host, Source::entering(aura))
            });
        }
        self.enchants_players(aura)
            && !(0..self.players.len()).any(|player| self.can_enchant_player(aura, player))
    }

    pub(crate) fn set_attachment(&mut self, attachment: GroupId, qty: &Qty, to: Option<GroupId>) {
        let to = to.map(|to| {
            self.split_and_pin_one(ZoneId::Battlefield, to)
                .unwrap_or(to)
        });
        let Some(from) = self
            .battlefield
            .find(attachment)
            .map(|g| g.state.attached_to)
        else {
            return;
        };
        if from == to
            || to
                .and_then(|to| self.battlefield.find(to))
                .is_some_and(|host| self.permanent_protected_from(host, attachment))
        {
            return;
        }
        let Some(attachment) = self.modify_battlefield_state(attachment, qty, |state| {
            state.attached_to = to;
            state.bestowed &= to.is_some();
            state.awaiting_attachment = false;
        }) else {
            return;
        };
        if to.is_some() {
            self.await_new_timestamp(attachment);
            self.stop_being_a_creature_while_attached(attachment);
        } else {
            self.be_a_creature_again(attachment);
        }
        let left = from.map(|from| GameEventKind::Unattached { attachment, from });
        let joined = to.map(|_| GameEventKind::Attached {
            attachment,
            target: to,
        });
        for kind in left.into_iter().chain(joined) {
            self.game_events.push(GameEvent {
                kind,
                qty: qty.clone(),
            });
        }
    }

    pub(crate) fn note_entering_aura(&mut self, gid: GroupId) {
        let unattached_aura = self.battlefield.find(gid).is_some_and(|g| {
            g.state.attached_to.is_none()
                && g.state.attached_to_player.is_none()
                && (self.enchant_filter_of(g).is_some() || self.enchants_players(g))
        });
        if unattached_aura && let Some(group) = self.battlefield.find_mut(gid) {
            group.state.awaiting_attachment = true;
        }
    }

    fn enchant_options(&self, aura: GroupId, filter: &Filter) -> Vec<GroupId> {
        let Some(group) = self.battlefield.find(aura) else {
            return Vec::new();
        };
        let controller = self.effective_controller(group);
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.id != aura)
            .filter(|g| self.matches_filter_static(g, filter, controller))
            .filter(|g| !self.permanent_protected_from(g, aura))
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn attach_to_player(&mut self, aura: GroupId, seat: usize) {
        self.modify_battlefield_state(aura, &Qty::ONE, |state| {
            state.attached_to_player = Some(seat);
            state.awaiting_attachment = false;
        });
    }

    pub(crate) fn enchant_chosen_player(&mut self, seat: usize) -> bool {
        let Some(aura) = self
            .battlefield
            .groups
            .iter()
            .find(|g| g.state.awaiting_attachment && self.enchants_players(g))
            .map(|g| g.id)
        else {
            return false;
        };
        self.pending_request = None;
        self.decision_log
            .push(Decision::ChoosePlayer { choice: seat });
        self.attach_to_player(aura, seat);
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        true
    }

    pub(crate) fn settle_unattached_aura(&mut self) -> bool {
        while let Some(aura) = self
            .battlefield
            .groups
            .iter()
            .find(|g| g.state.awaiting_attachment)
            .map(|g| g.id)
        {
            let Some(group) = self.battlefield.find(aura) else {
                break;
            };
            let seat = self.effective_controller(group);
            if self.enchants_players(group) {
                let options: Vec<usize> = (0..self.players.len())
                    .filter(|player| self.can_enchant_player(group, *player))
                    .collect();
                match options[..] {
                    [] => {
                        if let Some(group) = self.battlefield.find_mut(aura) {
                            group.state.awaiting_attachment = false;
                        }
                        continue;
                    }
                    [only] => self.attach_to_player(aura, only),
                    _ => {
                        self.pending_request = Some(DecisionRequest::ChoosePlayer {
                            seat,
                            options,
                            assists: false,
                            gift: None,
                            cancellable: false,
                            source_name: self.permanent_name(&group.state),
                            text: "Choose the player it enchants".to_string(),
                        });
                    }
                }
                return true;
            }
            let options = match self.enchant_filter_of(group) {
                Some(filter) if group.state.attached_to.is_none() => {
                    self.enchant_options(aura, &filter)
                }
                _ => Vec::new(),
            };
            match options[..] {
                [] => {
                    if let Some(group) = self.battlefield.find_mut(aura) {
                        group.state.awaiting_attachment = false;
                    }
                }
                [only] => {
                    self.set_attachment(aura, &Qty::ONE, Some(only));
                    return true;
                }
                _ => {
                    self.pending_request = Some(DecisionRequest::ChooseAttachment {
                        seat,
                        attachment: aura,
                        options,
                        optional: false,
                    });
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn apply_choose_attachment(
        &mut self,
        target: Option<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseAttachment {
            attachment,
            options,
            optional,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing what an Aura enchants".to_string(),
            ));
        };
        match target {
            Some(target) if options.contains(&target) => {
                self.pending_request = None;
                self.set_attachment(attachment, &Qty::ONE, Some(target));
            }
            None if optional => self.pending_request = None,
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "That permanent is not one of the choices".to_string(),
                ));
            }
        }
        self.decision_log
            .push(Decision::ChooseAttachment { target });
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    pub(crate) fn try_attach_entering_permanent(&mut self, perm_gid: GroupId, target_gid: GroupId) {
        let Some(perm_group) = self.battlefield.find(perm_gid) else {
            return;
        };
        if perm_gid == target_gid {
            return;
        }
        let perm_chars = self.compute_characteristics(perm_group);
        let perm_ctrl = perm_chars.controller;
        let enchant_filter = self.enchant_filter_of(perm_group);
        let is_aura = perm_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Aura"))
            || enchant_filter.is_some();
        let is_equipment = perm_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Equipment"));
        let is_fortification = perm_chars
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Fortification"));
        let is_creature = perm_chars
            .card_types
            .contains(&mtg_ir::card_type::CardType::Creature);

        let Some(target_group) = self.battlefield.find(target_gid) else {
            return;
        };
        let target_chars = self.compute_characteristics(target_group);

        let can_attach = if is_aura {
            !is_creature
                && enchant_filter
                    .as_ref()
                    .is_some_and(|f| self.matches_filter_static(target_group, f, perm_ctrl))
        } else if is_equipment {
            !is_creature
                && target_chars
                    .card_types
                    .contains(&mtg_ir::card_type::CardType::Creature)
        } else if is_fortification {
            !is_creature
                && target_chars
                    .card_types
                    .contains(&mtg_ir::card_type::CardType::Land)
        } else {
            false
        };

        if can_attach {
            self.set_attachment(perm_gid, &Qty::ONE, Some(target_gid));
        }
    }

    pub(crate) fn execute_attach_entering(
        &mut self,
        object: &mtg_ir::obj_ref::ObjRef,
        context: &crate::resolution::ResolutionContext,
    ) {
        let Some(crate::object::TargetChoice::Object(target_gid)) =
            context.current_targets.first().copied()
        else {
            return;
        };
        let items: Vec<GroupId> = match object {
            mtg_ir::obj_ref::ObjRef::Result(step) => context
                .steps
                .get(*step)
                .map(|res| res.objects.iter().map(|i| i.group_id).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        for raw_gid in items {
            let perm_gid = self
                .lki
                .moved_to(raw_gid)
                .and_then(|(z, id)| (z == crate::zone::ZoneId::Battlefield).then_some(id))
                .unwrap_or(raw_gid);
            self.try_attach_entering_permanent(perm_gid, target_gid);
        }
    }
}
