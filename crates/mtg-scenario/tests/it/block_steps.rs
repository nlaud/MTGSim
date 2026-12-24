use mtg_scenario::rules::{TestStatus, parse_rules, run_rules_with_cards};

fn status_of(blockers: &str) -> TestStatus {
    let script = format!(
        r#"rule 509.1a
title A step about blocks

card "Test Bear" {{0}} Creature - Bear 2/2
card "Test Statue" {{0}} Creature - Golem 2/2: This creature can't block.

test "cannot block"
    given seat 1 battlefield: Test Bear x1
    and seat 2 battlefield: {blockers}
    given turn 1 declare attackers, seat 1
    when seat 1 attacks with Test Bear against seat 2
    and seat 1 passes priority
    and seat 2 passes priority
    then seat 2 cannot block with Test Statue
"#
    );
    let file = parse_rules(&script, "block.rules".into()).expect("a rules file");
    run_rules_with_cards(&file, &[])
        .expect("a run")
        .remove(0)
        .status
}

#[test]
fn cannot_block_needs_a_seat_that_declares_blockers() {
    assert!(matches!(
        status_of("Test Statue x1, Test Bear x1"),
        TestStatus::Passed
    ));
    assert!(matches!(
        status_of("Test Statue x1"),
        TestStatus::Failed { .. }
    ));
}
