//! The grammar, split by clause kind.
//!
//! Each module owns one kind of clause, so work on one kind stays in one place.
//! `clause_module` names the module that owns a failing clause.

pub mod condition;
pub mod cost;
pub mod effect;
pub mod layout;
pub mod object_phrase;
pub mod replacement;
pub mod sentence;
pub mod static_ability;
pub mod stream;
pub mod trigger;

pub use cost::parse_costs;
pub use effect::clause::parse_verb_clause;
pub use effect::{parse_sentence, parse_sentences};
pub use object_phrase::{parse_noun_phrase, parse_value, parse_value_expression};
pub use sentence::{parse_line, try_parse_keyword_line};
pub use stream::TokenStream;

/// The grammar modules that own a kind of clause, as `parse-coverage --module` names them.
pub const GRAMMAR_MODULES: &[&str] = &[
    "trigger",
    "condition",
    "effect",
    "static_ability",
    "cost",
    "replacement",
    "object_phrase",
    "layout",
];

/// Names the grammar module that owns a failing clause.
/// The clause is the text the parser reports in `ParseError::Unparsed`.
pub fn clause_module(clause: &str) -> &'static str {
    let lower = clause.trim().to_lowercase();
    if lower.starts_with("when") || lower.starts_with("whenever") || lower.starts_with("at ") {
        "trigger"
    } else if lower.starts_with("if ") || lower.starts_with("as long as ") {
        "condition"
    } else if lower.starts_with("instead") || lower.contains(" would ") {
        "replacement"
    } else if lower.contains(':') || lower.starts_with('{') || lower.starts_with("pay ") {
        "cost"
    } else if lower.starts_with("as ~")
        || lower.starts_with("~ enters")
        || lower.contains("get +")
        || lower.contains("gets +")
        || lower.contains("have ")
        || lower.contains("has ")
    {
        "static_ability"
    } else {
        "effect"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clauses_land_in_their_module() {
        assert_eq!(clause_module("Whenever a thing happens,"), "trigger");
        assert_eq!(clause_module("if you control a thing,"), "condition");
        assert_eq!(clause_module("{T}: do a thing"), "cost");
        assert_eq!(
            clause_module("~ gets +1/+1 until end of turn."),
            "static_ability"
        );
        assert_eq!(clause_module("scry 1."), "effect");
        for name in ["trigger", "condition", "cost", "static_ability", "effect"] {
            assert!(GRAMMAR_MODULES.contains(&name));
        }
    }
}
