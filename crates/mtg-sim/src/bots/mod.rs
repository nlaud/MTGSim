//! Built-in bots.

pub mod external;
pub mod heuristic;
pub mod search;

pub use external::ExternalBot;
pub use heuristic::HeuristicBot;
pub use search::SearchBot;
