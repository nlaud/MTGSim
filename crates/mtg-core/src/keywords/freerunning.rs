use crate::game::Game;
use crate::object::GroupId;

impl Game {
    pub(crate) fn note_freerunning_damage(&mut self, source: GroupId) {
        if !self
            .catalog
            .may_have_keyword(mtg_ir::KeywordId::Freerunning)
        {
            return;
        }
        let Some(group) = self.battlefield.find(source) else {
            return;
        };
        let controller = self.effective_controller(group);
        let allows = self.with_characteristics(group, |c| {
            c.card_types
                .contains(&mtg_ir::card_type::CardType::Creature)
                && (group.state.commander.is_some()
                    || c.subtypes
                        .iter()
                        .any(|subtype| subtype.eq_ignore_ascii_case("Assassin")))
        });
        if allows {
            self.tally_mut(controller).freerunning = true;
        }
    }
}
