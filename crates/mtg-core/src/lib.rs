//! Game state and rules engine for Magic: The Gathering, with no I/O.

pub mod catalog;
pub mod decision;
pub mod game;
pub mod object;
pub mod qty;
pub mod replay;
pub mod rng;
pub mod turn;
pub mod view;
pub mod zone;

pub use catalog::{CardCatalog, CardDef, CardType, SimpleCatalog, TokenDef};
pub use decision::{Decision, DecisionError, DecisionRequest, GameOver, PriorityAction};
pub use game::{Game, GameStage, PlayerState};
pub use object::{Group, GroupId, ObjectKind, ObjectState, PlayerId};
pub use qty::Qty;
pub use replay::{FormatConfig, ReplayFile, replay};
pub use rng::Rng;
pub use turn::{Phase, Step};
pub use view::{FullView, GroupView, ObjectViewState, PlayerFullView, PlayerSeatView, SeatView};
pub use zone::{LkiStore, ObjectSnapshot, OrderedZone, UnorderedZone, ZoneId, ZoneKind};

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_version_not_empty() {
        assert!(!ENGINE_VERSION.is_empty());
    }
}
