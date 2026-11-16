//! Game state and rules engine for Magic: The Gathering, with no I/O.

pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_version_not_empty() {
        assert!(!ENGINE_VERSION.is_empty());
    }
}
