use mtg_ir::effect::{Effect, LibraryCardDest};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordAbility, KeywordQuality};
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::qty::Qty;
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn triggers(keyword: &KeywordAbility) -> Vec<TriggeredAbility> {
    let Some(KeywordQuality::Filter(partner)) = &keyword.quality else {
        return Vec::new();
    };
    let enters = EventPattern::ZoneChange {
        filter: Filter::SelfRef,
        from: None,
        to: Some(ZoneKind::Battlefield),
    };
    let search = Effect::SearchLibrary {
        searcher: PlayerRef::Target(TargetSpec::single(TargetFilter::Player)),
        library_owner: PlayerRef::Target(TargetSpec::single(TargetFilter::Player)),
        filter: Some(partner.clone()),
        count: Value::Fixed(Qty::ONE),
        up_to: false,
        reveal: true,
        dest: LibraryCardDest::Hand,
        tapped: false,
        shuffle: true,
        shuffle_before_put: false,
        also_graveyard: false,
        may: true,
        undefined_quality: false,
        outside_game: false,
    };
    vec![super::event_trigger(enters, vec![search])]
}
