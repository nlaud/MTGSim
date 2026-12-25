use crate::game::Game;
use crate::qty::Qty;
use mtg_ir::card_face::CardFace;
use mtg_ir::keyword::{KeywordId, KeywordQuality};

impl Game {
    pub(crate) fn affinity_reduction(&self, seat: usize, card_id: &str, face: &CardFace) -> u32 {
        self.keyword_abilities_of_spell(seat, card_id, face, KeywordId::Affinity)
            .iter()
            .map(|affinity| match &affinity.quality {
                Some(KeywordQuality::Filter(filter)) => self
                    .battlefield
                    .groups
                    .iter()
                    .filter(|group| {
                        self.effective_controller(group) == seat
                            && self.matches_filter_static(group, filter, seat)
                    })
                    .fold(Qty::ZERO, |total, group| total + &group.qty)
                    .to_usize()
                    .and_then(|count| u32::try_from(count).ok())
                    .unwrap_or(u32::MAX),
                _ => 0,
            })
            .fold(0, u32::saturating_add)
    }
}
