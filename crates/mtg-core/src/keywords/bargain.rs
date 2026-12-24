use crate::game::{Game, PendingCast};
use crate::object::GroupId;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::Value;
use mtg_ir::qty::Qty;
use mtg_ir::trigger::Condition;

pub(crate) fn cost() -> Vec<Cost> {
    vec![Cost::Sacrifice {
        filter: Filter::Or(vec![
            Filter::HasType(CardType::Artifact),
            Filter::HasType(CardType::Enchantment),
            Filter::Token,
        ]),
        count: Value::Fixed(Qty::ONE),
    }]
}

fn less_when_bargained(face: &CardFace) -> Option<ManaCost> {
    let mut less: Option<ManaCost> = None;
    for ability in &face.abilities {
        let Ability::Static(ability) = ability else {
            continue;
        };
        if ability.condition != Some(Condition::WasCastFor(KeywordId::Bargain)) {
            continue;
        }
        for modification in &ability.modifications {
            if let ContinuousModification::CostReduction(mana) = modification {
                less = Some(less.unwrap_or_default().add(mana));
            }
        }
    }
    less
}

impl Game {
    pub(crate) fn less_the_bargain(
        &self,
        pending: &PendingCast,
        face: &CardFace,
        cost: ManaCost,
    ) -> ManaCost {
        let bargained = pending
            .optional
            .iter()
            .flatten()
            .any(|paid| paid.keyword == KeywordId::Bargain);
        match less_when_bargained(face).filter(|_| bargained) {
            Some(less) => cost.reduce(&less),
            None => cost,
        }
    }

    pub(crate) fn costs_when_bargained(
        &self,
        seat: usize,
        card: GroupId,
        face: &CardFace,
    ) -> Vec<ManaCost> {
        let Some(less) = less_when_bargained(face) else {
            return Vec::new();
        };
        face.mana_cost
            .iter()
            .map(|mana| mana.reduce(&less))
            .filter(|mana| self.can_pay_queued_costs(seat, card, &cost(), mana))
            .collect()
    }
}
