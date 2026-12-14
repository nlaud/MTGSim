use crate::ability::{Ability, OpeningHandAbility, SpecialAction, StaticAbility};
use crate::effect::Effect;
use crate::filter::Filter;
use crate::mentions::{Variant, mentions};
use crate::obj_ref::PlayerRef;
use crate::trigger::TriggeredAbility;
use crate::visit::{VisitMut, visit_filter_mut, visit_static_ability_mut};
use std::sync::LazyLock;

static CONTROLLED_BY: LazyLock<[Variant; 1]> =
    LazyLock::new(|| [Variant::of(&Filter::ControlledBy(Box::new(PlayerRef::You)))]);

/// Whether the effect, or an ability it grants or creates, has a `Filter::ControlledBy`.
pub fn mentions_controlled_by(effect: &Effect) -> bool {
    mentions(effect, &*CONTROLLED_BY)
}

/// Replaces each `Filter::ControlledBy` of the effect with the filter `rewrite` gives for its
/// player, and keeps the ones it gives none for. The abilities the effect grants or creates keep
/// theirs: "that player" in them is the player of their own trigger.
pub fn rewrite_controlled_by(
    effect: &mut Effect,
    rewrite: impl FnMut(&PlayerRef) -> Option<Filter>,
) {
    Rewriter { rewrite }.visit_effect(effect);
}

/// Like `rewrite_controlled_by`, for the filters, modifications and replacement of a static
/// ability.
pub fn rewrite_controlled_by_in_static(
    ability: &mut StaticAbility,
    rewrite: impl FnMut(&PlayerRef) -> Option<Filter>,
) {
    visit_static_ability_mut(&mut Rewriter { rewrite }, ability);
}

struct Rewriter<F> {
    rewrite: F,
}

impl<F: FnMut(&PlayerRef) -> Option<Filter>> VisitMut for Rewriter<F> {
    fn visit_filter(&mut self, node: &mut Filter) {
        let Filter::ControlledBy(player) = node else {
            visit_filter_mut(self, node);
            return;
        };
        if let Some(filter) = (self.rewrite)(player) {
            *node = filter;
        }
    }

    fn visit_ability(&mut self, _: &mut Ability) {}
    fn visit_static_ability(&mut self, _: &mut StaticAbility) {}
    fn visit_triggered_ability(&mut self, _: &mut TriggeredAbility) {}
    fn visit_opening_hand_ability(&mut self, _: &mut OpeningHandAbility) {}
    fn visit_special_action(&mut self, _: &mut SpecialAction) {}
}
