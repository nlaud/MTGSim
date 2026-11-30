//! Keyword abilities (rule 702), one file per keyword.
//!
//! Adding a keyword adds one file here, one `mod` line and one `pub use` line below.
//! The `pub use` lines are the registration table: the rest of the engine asks
//! `crate::keywords` and never names a keyword file.

mod deathtouch;
mod first_strike;
mod flying;
mod haste;
mod hexproof;
mod indestructible;
mod lifelink;
mod menace;
mod trample;
mod vigilance;

pub use deathtouch::has_deathtouch;
pub use first_strike::{has_first_strike_damage, has_regular_combat_damage};
pub use flying::can_block;
pub use haste::can_attack;
pub use hexproof::{is_hexproof_against, is_untargetable_by};
pub use indestructible::is_indestructible;
pub use lifelink::has_lifelink;
pub use menace::min_blockers;
pub use trample::has_trample;
pub use vigilance::taps_on_attack;
