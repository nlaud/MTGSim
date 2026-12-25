use crate::continuous::ComputedCharacteristics;
use crate::game::Game;
use crate::keywords::keyword_abilities;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordId, KeywordQuality};

pub fn landwalk_stops_blocks(
    game: &Game,
    attacker: &ComputedCharacteristics,
    defender_seat: usize,
) -> bool {
    let filters: Vec<&Filter> = keyword_abilities(&attacker.abilities, KeywordId::Landwalk)
        .filter(|ka| !attacker.ignores_ability(ka))
        .filter_map(|ka| match &ka.quality {
            Some(KeywordQuality::Filter(filter)) => Some(filter),
            _ => None,
        })
        .collect();
    !filters.is_empty()
        && game.battlefield.groups.iter().any(|group| {
            game.effective_controller(group) == defender_seat
                && filters
                    .iter()
                    .any(|filter| game.matches_filter_static(group, filter, defender_seat))
        })
}
