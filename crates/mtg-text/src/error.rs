use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseError {
    #[error("Unrecognized text: '{0}'")]
    Unparsed(String),
    #[error("Unsupported mana symbol: '{0}'")]
    UnsupportedMana(String),
    #[error("Invalid power/toughness: '{0}'")]
    InvalidPowerToughness(String),
    #[error("Invalid type line: '{0}'")]
    InvalidTypeLine(String),
}
