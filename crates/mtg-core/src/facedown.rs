//! Face-down spells and permanents: morph, megamorph, disguise, manifest and cloak (rule 708).

use crate::catalog::CardDef;
use crate::decision::{DecisionError, DecisionRequest, PriorityAction, SpecialActionKind};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Effect, ManifestKind};
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::CounterKind;
use std::sync::LazyLock;

/// What the log calls an object that is face down.
pub(crate) const FACE_DOWN_NAME: &str = "a face-down card";

/// The cost of casting a card face down (rules 702.37 and 702.168).
pub fn face_down_cast_cost() -> ManaCost {
    ManaCost {
        generic: 3,
        ..Default::default()
    }
}

/// The characteristics of a spell cast face down (rules 708.2 and 708.4).
pub fn face_down_card_face() -> CardFace {
    CardFace {
        mana_cost: Some(face_down_cast_cost()),
        card_types: vec![CardType::Creature],
        power: Some(2),
        toughness: Some(2),
        ..Default::default()
    }
}

/// What a face-down spell or permanent looks like to the game: a 2/2 creature with no mana
/// cost, colors, name or subtypes (rule 708.2a). Casting it costs {3} all the same.
static SEEN_FACE_DOWN: LazyLock<CardFace> = LazyLock::new(|| CardFace {
    mana_cost: None,
    ..face_down_card_face()
});

impl CardDef {
    /// The face that the rest of the game sees on a spell or permanent: the face in use, or
    /// the plain 2/2 creature of a face-down object.
    pub(crate) fn seen_face<'a>(&'a self, state: &ObjectState) -> &'a CardFace {
        if state.face_down {
            &SEEN_FACE_DOWN
        } else {
            self.active_face(state)
        }
    }
}

impl Game {
    /// What turning a face-down permanent face up costs, and whether the creature gets a
    /// +1/+1 counter for it (rules 702.37b, 708.7): the cost of the morph, megamorph or
    /// disguise ability of the card, or the mana cost of a manifested or cloaked creature card.
    pub(crate) fn turn_up_cost(&self, gid: GroupId) -> Option<(ManaCost, bool)> {
        let group = self.battlefield.find(gid)?;
        if !group.state.face_down {
            return None;
        }
        let def = self.get_card_def(&group.state.kind)?;
        let face = def.faces.first().unwrap_or(&def.face);
        for cost in &face.alternative_costs {
            match cost {
                Cost::Morph(mc) | Cost::Disguise(mc) => return Some((mc.clone(), false)),
                Cost::Megamorph(mc) => return Some((mc.clone(), true)),
                _ => {}
            }
        }
        if group.state.manifested && face.card_types.contains(&CardType::Creature) {
            return face.mana_cost.clone().map(|c| (c, false));
        }
        None
    }

    /// The special actions a seat can take with its face-down permanents now (rule 708.7).
    pub(crate) fn face_up_actions(&self, seat: usize) -> Vec<PriorityAction> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.state.face_down && self.effective_controller(g) == seat)
            .filter(|g| {
                self.turn_up_cost(g.id)
                    .is_some_and(|(cost, _)| self.can_afford(seat, &cost))
            })
            .map(|g| PriorityAction::Special {
                group_id: g.id,
                action: SpecialActionKind::TurnFaceUp,
            })
            .collect()
    }

    /// The special actions to unlock the doors of the Rooms a seat controls (rule 709.5e).
    pub(crate) fn unlock_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut out = Vec::new();
        for g in &self.battlefield.groups {
            for door in self.locked_doors(g.id) {
                if self.unlock_action_legal(seat, g.id, door) {
                    out.push(PriorityAction::Special {
                        group_id: g.id,
                        action: SpecialActionKind::UnlockDoor { door },
                    });
                }
            }
        }
        out
    }

    /// Pays the turn-up cost of a face-down permanent and turns it face up (rule 708.7). Returns
    /// false while the player still has to pay.
    pub(crate) fn turn_face_up_by_cost(
        &mut self,
        seat: usize,
        gid: GroupId,
    ) -> Result<bool, DecisionError> {
        let (cost, megamorph) = self
            .turn_up_cost(gid)
            .ok_or(DecisionError::ObjectNotFound(gid.0))?;
        if !self.pay_for_special(seat, &cost, gid, SpecialActionKind::TurnFaceUp)? {
            return Ok(false);
        }
        self.turn_face_up(gid, &Qty::ONE, megamorph);
        Ok(true)
    }

    /// Turns a face-down permanent face up. Its copiable values revert to the normal ones, and
    /// no enters-the-battlefield ability triggers (rule 708.8).
    pub(crate) fn turn_face_up(&mut self, gid: GroupId, qty: &Qty, megamorph: bool) {
        let Some(group) = self.battlefield.find(gid) else {
            return;
        };
        if !group.state.face_down {
            return;
        }
        // A face-down merged permanent with an instant or sorcery card in it cannot be turned
        // face up: its controller reveals it and it stays face down (rule 731.2g).
        if self.merged_has_instant_or_sorcery(&group.state) {
            let name = self.revealed_name(&group.state);
            self.log_events.push(crate::game::LogEvent::Note(format!(
                "The face-down card {name} is revealed and stays face down"
            )));
            return;
        }
        if self.as_turned_face_up_choice(gid).is_some() {
            // One question at a time, one for each permanent of a pile: the others wait for
            // the answer to the first.
            let idle = self.turn_up_choices.is_empty();
            for _ in 0..qty.to_usize().unwrap_or(1) {
                self.turn_up_choices.push((gid, megamorph));
            }
            if idle {
                self.ask_turn_up_choice();
            }
            return;
        }
        self.finish_turn_face_up(gid, qty, megamorph, None);
    }

    /// Asks the controller of the first waiting permanent for its characteristics.
    fn ask_turn_up_choice(&mut self) {
        let Some(&(gid, _)) = self.turn_up_choices.first() else {
            return;
        };
        let (Some(group), Some(options)) = (
            self.battlefield.find(gid),
            self.as_turned_face_up_choice(gid),
        ) else {
            return;
        };
        let seat = self.effective_controller(group);
        let asker = self.enters_choose_asker(&group.state);
        self.pending_request = Some(crate::decision::DecisionRequest::ChooseNamed {
            seat,
            object: gid,
            options: options
                .into_iter()
                .enumerate()
                .map(|(index, option)| mtg_ir::ChosenValue::Characteristics { index, option })
                .collect(),
            words: Vec::new(),
            choice_kind: None,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    /// Turns the permanent that was asked about face up with its chosen characteristics, then
    /// asks about the next one. After the last one, a spell or ability that turned them up goes
    /// on. A player who took the special action keeps priority (rule 117.3c).
    pub(crate) fn answer_turn_up_choice(&mut self, value: mtg_ir::ChosenValue) {
        if self.turn_up_choices.is_empty() {
            return;
        }
        let (gid, megamorph) = self.turn_up_choices.remove(0);
        self.pending_request = None;
        self.finish_turn_face_up(gid, &Qty::ONE, megamorph, Some(value));
        if !self.turn_up_choices.is_empty() {
            self.ask_turn_up_choice();
        } else if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
            if self.pending_request.is_none() {
                self.priority_player = Some(self.active_player);
                self.consecutive_passes = 0;
            }
        } else {
            self.consecutive_passes = 0;
        }
    }

    pub(crate) fn finish_turn_face_up(
        &mut self,
        gid: GroupId,
        qty: &Qty,
        megamorph: bool,
        chosen: Option<mtg_ir::ChosenValue>,
    ) {
        // "As this is turned face up" abilities apply while it is turned over, not afterward
        // (rule 708.11).
        let as_turned_up = self.as_turned_face_up_counters(gid);
        let attach_effect = self.as_turned_face_up_attach(gid);
        let new_gid = self
            .modify_battlefield_state(gid, qty, |s| {
                for (counter, count) in &as_turned_up {
                    let entry = s.counters.entry(*counter).or_insert(Qty::ZERO);
                    *entry = &*entry + count;
                }
                if let Some(c) = chosen.clone() {
                    s.chosen = Some(c);
                }
                s.face_down = false;
                // Turning face up gives the permanent a new timestamp (rule 613.7f).
                s.timestamp = crate::object::Stamp(0);
                for part in &mut s.merged {
                    part.face_down = false;
                }
                s.manifested = false;
                s.face_down_ward = false;
                if megamorph {
                    let entry = s.counters.entry(CounterKind::P1P1).or_insert(Qty::ZERO);
                    *entry = &*entry + &Qty::ONE;
                }
            })
            .unwrap_or(gid);
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::TurnedFaceUp { object: new_gid },
            qty: qty.clone(),
        });
        // An Aura that turns face up with nothing letting it attach stays unattached, and the
        // state-based action check puts it into its owner's graveyard (rule 704.5m).
        if let Some((extra_filter, optional)) = attach_effect {
            self.attach_turned_up_aura(new_gid, extra_filter.as_ref(), optional);
        }
    }

    fn as_turned_face_up_choice(
        &self,
        gid: GroupId,
    ) -> Option<Vec<mtg_ir::replacement::EnterCharacteristicOption>> {
        let group = self.battlefield.find(gid)?;
        let def = self.get_card_def(&group.state.kind)?;
        for ability in def.faces.iter().flat_map(|f| f.abilities.iter()) {
            if let mtg_ir::Ability::Static(sa) = ability
                && let Some(rep) = &sa.replacement
                && let mtg_ir::replacement::ReplacementKind::AsEntersChoose {
                    choice:
                        mtg_ir::replacement::AsEntersChoice::CharacteristicOptions {
                            options,
                            as_turned_face_up: true,
                        },
                } = &rep.kind
                && !options.is_empty()
            {
                return Some(options.clone());
            }
        }
        None
    }

    /// A face-down object that leaves the battlefield or the stack, or whose owner leaves the
    /// game, is revealed to all players (rule 708.9).
    pub(crate) fn reveal_if_face_down(&mut self, state: &crate::object::ObjectState) {
        if state.face_down {
            let name = self.revealed_name(state);
            self.log_events.push(crate::game::LogEvent::Note(format!(
                "The face-down card {name} is revealed"
            )));
        }
    }

    /// Reveals the face-down spells and permanents of a player who leaves the game, or of every
    /// player when the game ends (rule 708.9).
    pub(crate) fn reveal_face_down_objects(&mut self, owner: Option<PlayerId>) {
        let hidden: Vec<ObjectState> = self
            .battlefield
            .groups
            .iter()
            .chain(&self.stack.runs)
            .filter(|g| g.state.face_down && owner.is_none_or(|o| g.state.owner == o))
            .map(|g| g.state.clone())
            .collect();
        for state in &hidden {
            self.reveal_if_face_down(state);
        }
    }

    /// The counters that "as this is turned face up" abilities of a face-down card put on it
    /// (rule 708.11).
    fn as_turned_face_up_counters(&self, gid: GroupId) -> Vec<(CounterKind, Qty)> {
        let Some(group) = self.battlefield.find(gid) else {
            return Vec::new();
        };
        let Some(def) = self.get_card_def(&group.state.kind) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for ability in def.faces.iter().flat_map(|f| f.abilities.iter()) {
            if let mtg_ir::Ability::Static(sa) = ability
                && let Some(rep) = &sa.replacement
                && let mtg_ir::replacement::ReplacementKind::AsTurnedFaceUp { counter, count } =
                    &rep.kind
            {
                found.push((*counter, self.eval_enters_count(count, gid)));
            }
        }
        found
    }

    /// The filter of an "as this Aura is turned face up, attach it to ..." ability, if the
    /// face-up card has one, and whether attaching is a "may" (rules 303.4k, 614.1e).
    fn as_turned_face_up_attach(&self, gid: GroupId) -> Option<(Option<mtg_ir::Filter>, bool)> {
        let group = self.battlefield.find(gid)?;
        let def = self.get_card_def(&group.state.kind)?;
        for ability in def.faces.iter().flat_map(|f| f.abilities.iter()) {
            if let mtg_ir::Ability::Static(sa) = ability
                && let Some(rep) = &sa.replacement
                && let mtg_ir::replacement::ReplacementKind::AsTurnedFaceUpAttach {
                    filter,
                    optional,
                } = &rep.kind
            {
                return Some((filter.clone(), *optional));
            }
        }
        None
    }

    /// Attaches an Aura that is turning face up under an effect that allows it, checking the
    /// Aura's face-up enchant ability and any filter on the effect (rule 303.4k).
    fn attach_turned_up_aura(
        &mut self,
        aura: GroupId,
        extra_filter: Option<&mtg_ir::Filter>,
        optional: bool,
    ) {
        let Some(group) = self.battlefield.find(aura) else {
            return;
        };
        if group.state.attached_to.is_some() {
            return;
        }
        let Some(enchant_filter) = self.enchant_filter_of(group) else {
            return;
        };
        let controller = self.effective_controller(group);
        let options: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| g.id != aura)
            .filter(|g| self.matches_filter_static(g, &enchant_filter, controller))
            .filter(|g| extra_filter.is_none_or(|f| self.matches_filter_static(g, f, controller)))
            .map(|g| g.id)
            .collect();
        match options[..] {
            [] => {}
            [only] if !optional => self.set_attachment(aura, &Qty::ONE, Some(only)),
            _ => {
                self.pending_request = Some(DecisionRequest::ChooseAttachment {
                    seat: controller,
                    attachment: aura,
                    options,
                    optional,
                });
            }
        }
    }

    /// Turns a face-up permanent face down as a 2/2 creature with no name, types or abilities
    /// (rule 708.2a). A face-down permanent stays as it is (rule 708.2b), and a double-faced
    /// permanent cannot be turned face down (rule 712.13).
    pub(crate) fn turn_face_down(&mut self, gid: GroupId) {
        let Some(group) = self.battlefield.find(gid) else {
            return;
        };
        if group.state.face_down || group.state.melded.is_some() {
            return;
        }
        let ObjectKind::Card(_) = &group.state.kind else {
            return;
        };
        let double_faced = |kind: &ObjectKind| {
            self.get_card_def(kind)
                .is_none_or(|d| d.faces.len() > 1 && d.layout != mtg_ir::CardLayout::Split)
        };
        // A face-up merged permanent with a double-faced component is not turned face down
        // (rule 731.2j).
        if double_faced(&group.state.kind)
            || group
                .state
                .merged
                .iter()
                .any(|part| matches!(part.kind, ObjectKind::Card(_)) && double_faced(&part.kind))
        {
            return;
        }
        let one = Qty::ONE;
        self.modify_battlefield_state(gid, &one, |s| {
            s.face_down = true;
            // Turning face down gives the permanent a new timestamp (rule 613.7f).
            s.timestamp = crate::object::Stamp(0);
            // Each component turns face down with it (rule 731.2f).
            for part in &mut s.merged {
                part.face_down = true;
            }
        });
        self.bump_characteristics_generation();
    }

    pub(crate) fn action_face_down(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        match eff {
            Effect::TurnFaceDown { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, _, _) in affected {
                    self.turn_face_down(gid);
                }
            }
            Effect::TurnFaceUp { target } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, qty, _) in affected {
                    self.turn_face_up(gid, &qty, false);
                }
            }
            Effect::RevealFaceDown {
                target,
                if_type,
                optional,
            } => {
                let affected = self.get_affected_groups(target, controller, context);
                for (gid, _, state) in affected {
                    if let ObjectKind::Card(ref card_id) = state.kind {
                        self.log_events.push(crate::game::LogEvent::Reveal {
                            seat: state.controller.0,
                            card_id: card_id.clone(),
                        });
                    }
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::Reveal {
                            player: state.controller.0,
                            card: gid,
                        },
                        qty: Qty::ONE,
                    });
                    // Rule 708.12: check the printed/front-face characteristics of the card
                    // beneath, ignoring continuous effects that apply to the face-down permanent.
                    if let Some(ct) = if_type {
                        let matches_type = matches!(state.kind, ObjectKind::Card(_))
                            && self
                                .get_card_def(&state.kind)
                                .is_some_and(|def| def.face.card_types.contains(ct));
                        if matches_type {
                            if *optional {
                                let source_name = self
                                    .stack
                                    .find(context.source)
                                    .map(|g| self.object_name(&g.state))
                                    .unwrap_or_default();
                                context.pending_reveal_turn_up = Some(gid);
                                self.pending_request = Some(DecisionRequest::ChooseOptional {
                                    seat: controller,
                                    ability: context.source,
                                    source_name,
                                    text: "Turn it face up?".to_string(),
                                    skips_step: false,
                                });
                            } else {
                                self.turn_face_up(gid, &Qty::ONE, false);
                            }
                        }
                    }
                }
            }
            Effect::Manifest { player, kind } => {
                for seat in self.eval_context_player(player, controller, context) {
                    self.begin_manifest(seat, *kind, context);
                }
            }
            _ => {}
        }
    }

    /// Manifests, cloaks, or manifests dread from the top of a library (rule 701.40).
    fn begin_manifest(&mut self, seat: usize, kind: ManifestKind, context: &mut ResolutionContext) {
        if self.players[seat].library.runs.is_empty() {
            return;
        }
        if kind == ManifestKind::ManifestDread {
            // The player looks at the top two cards, manifests one and puts the other into the
            // graveyard. With one card, that card is manifested.
            let cards = expand_top(self, seat, 2);
            if cards.len() == 2 {
                let piles = cards.iter().map(|c| vec![self.pile_card(c)]).collect();
                context.pending_piles = Some(crate::piles::PileState {
                    library_owner: seat,
                    cards,
                    first_pile: None,
                    separator: seat,
                    picker: seat,
                });
                context.manifest_dread = true;
                self.pending_request = Some(DecisionRequest::ChoosePile {
                    seat,
                    piles,
                    purpose: crate::piles::PilePurpose::Manifest,
                });
                return;
            }
        }
        self.manifest_top_card(seat, kind == ManifestKind::Cloak);
    }

    /// Puts the top card of a library onto the battlefield face down (rule 701.40a).
    pub(crate) fn manifest_top_card(&mut self, seat: usize, cloak: bool) {
        let Some(top) = self.players[seat].library.runs.first().map(|g| g.id) else {
            return;
        };
        let new_id = self.gen_group_id();
        let Some(group) = self.players[seat].library.split_off(top, &Qty::ONE, new_id) else {
            return;
        };
        self.put_face_down(seat, group, cloak, ZoneId::Library(seat));
    }

    /// Puts a card onto the battlefield face down under a player's control, as a manifested
    /// or cloaked 2/2 creature.
    pub(crate) fn put_face_down(&mut self, seat: usize, group: Group, cloak: bool, from: ZoneId) {
        let mut state = group.state;
        state.become_new_object();
        state.face_down = true;
        state.manifested = true;
        state.face_down_ward = cloak;
        state.controller = crate::object::PlayerId(seat);
        state.summoning_sick = true;
        let new_gid = self.gen_group_id();
        let gid = self.battlefield.insert(state, Qty::ONE, false, new_gid);
        self.bump_characteristics_generation();
        self.apply_enters_battlefield_replacements(gid, seat);
        self.game_events.push(GameEvent {
            kind: GameEventKind::ZoneChange {
                object: gid,
                from,
                to: ZoneId::Battlefield,
            },
            qty: Qty::ONE,
        });
    }
}

/// The states of the top `n` cards of a library.
fn expand_top(game: &Game, seat: usize, n: usize) -> Vec<crate::object::ObjectState> {
    let mut cards = Vec::new();
    'outer: for run in &game.players[seat].library.runs {
        let times = run.qty.to_usize().unwrap_or(1);
        for _ in 0..times {
            if cards.len() >= n {
                break 'outer;
            }
            cards.push(run.state.clone());
        }
    }
    cards
}
