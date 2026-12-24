use crate::game::Game;
use crate::mana_payment::PHYREXIAN_LIFE;
use crate::object::ObjectState;
use crate::qty::Qty;
use mtg_ir::CardFace;
use mtg_ir::keyword::KeywordId;

const LOYALTY_FOR_EACH_SYMBOL: u32 = 2;

pub(crate) fn loyalty_entered_with(face: &CardFace, state: &ObjectState, printed: i32) -> Qty {
    let missing = if face.keywords.contains(&KeywordId::Compleated) {
        state.phyrexian_paid_with_life * LOYALTY_FOR_EACH_SYMBOL
    } else {
        0
    };
    Qty::from((i64::from(printed) - i64::from(missing)).max(0))
}

impl Game {
    pub(crate) fn note_symbols_paid_with_life(&mut self, life: u32) {
        if life > 0
            && let Some(pending) = &mut self.pending_cast
        {
            pending.phyrexian_paid_with_life += life / PHYREXIAN_LIFE;
        }
    }
}
