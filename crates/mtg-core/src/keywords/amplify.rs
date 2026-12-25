use super::enter_asks::Asked;
use crate::decision::{DecisionError, DecisionRequest, HandCardsPurpose};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::EnterAsk;
use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::{CardType, subtype_fits};
use mtg_ir::continuous::ALL_CREATURE_TYPES;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::ReplacementKind;

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::as_enters(ReplacementKind::Amplify { count }, None)
}

pub(super) fn share_a_creature_type(one: &[String], other: &[String]) -> bool {
    let every = |types: &[String]| types.iter().any(|t| t == ALL_CREATURE_TYPES);
    let is_creature_type = |t: &String| subtype_fits(t, &[CardType::Creature]);
    let shares_a_type_of = |types: &[String], with: &[String]| {
        types.iter().filter(|t| is_creature_type(t)).any(|t| {
            t == ALL_CREATURE_TYPES || every(with) || with.iter().any(|w| w.eq_ignore_ascii_case(t))
        })
    };
    shares_a_type_of(one, other) || shares_a_type_of(other, one)
}

impl Game {
    fn cards_to_reveal_for_amplify(&self, seat: usize, entering: GroupId) -> Vec<GroupId> {
        let Some(group) = self.battlefield.find(entering) else {
            return Vec::new();
        };
        let types = self.compute_characteristics(group).subtypes.clone();
        self.players[seat]
            .hand
            .groups
            .iter()
            .filter(|g| {
                matches!(g.state.kind, ObjectKind::Card(_))
                    && share_a_creature_type(
                        &types,
                        &self.printed_characteristics(&g.state).subtypes,
                    )
            })
            .map(|g| g.id)
            .collect()
    }

    pub(super) fn ask_amplify(&mut self, object: GroupId, seat: usize) -> Asked {
        let options = self.cards_to_reveal_for_amplify(seat, object);
        if options.is_empty() {
            return Asked::Nothing;
        }
        let asker = self.entering_asker(object);
        self.pending_request = Some(DecisionRequest::ChooseHandCards {
            seat,
            object,
            options: options.clone(),
            min: 0,
            max: None,
            purpose: HandCardsPurpose::Amplify,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        Asked::Candidates(options)
    }

    pub(crate) fn finish_amplify(
        &mut self,
        seat: usize,
        revealed: &[GroupId],
    ) -> Result<(), DecisionError> {
        let (mut event, ask) = self.take_enter_ask()?;
        self.reveal_hand_cards(seat, revealed);
        if let EnterAsk::Amplify(each) = ask
            && !revealed.is_empty()
        {
            let count = Value::Product(
                Box::new(each),
                Box::new(Value::Fixed(Qty::from(revealed.len() as i64))),
            );
            self.add_enter_counters(&mut event, CounterKind::P1P1, count);
        }
        self.resume_enter(event);
        Ok(())
    }
}
