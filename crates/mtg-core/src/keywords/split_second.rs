use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn split_second_spells(&self) -> Vec<GroupId> {
        self.stack
            .iter_top_to_bottom()
            .filter(|spell| {
                !matches!(spell.state.kind, ObjectKind::Ability(_))
                    && self.with_characteristics(spell, |c| c.has_keyword(KeywordId::SplitSecond))
            })
            .map(|spell| spell.id)
            .collect()
    }

    pub(crate) fn split_second_holds(&self) -> bool {
        !self.split_second_spells().is_empty()
    }
}
