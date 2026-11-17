use mtg_core::{CardType, GroupId, ObjectState, PlayerId, Qty, TokenDef, UnorderedZone};
use std::time::Instant;

#[test]
fn test_counted_state_scaling_under_10ms() {
    let mut battlefield = UnorderedZone::new();
    let mut exile = UnorderedZone::new();
    let mut next_id = 1u64;
    let mut gen_id = || {
        let id = GroupId(next_id);
        next_id += 1;
        id
    };

    let token = TokenDef::new(
        "Test Bear Token",
        vec![CardType::Creature],
        Some(2),
        Some(2),
    );
    let state = ObjectState::new_token(token, PlayerId(0));
    let huge_qty = Qty::from(1_000_000_000_000i64); // 10^12

    // 1. Create 10^12 tokens
    let start = Instant::now();
    let gid = battlefield.insert(state, huge_qty, false, gen_id());
    let create_duration = start.elapsed();
    assert!(
        create_duration.as_millis() < 10,
        "Create took {create_duration:?}"
    );

    // 2. Tap 5
    let start = Instant::now();
    let tapped_id = battlefield
        .modify_state(gid, &Qty::from(5), |s| s.tapped = true, gen_id())
        .expect("tap 5");
    let tap_duration = start.elapsed();
    assert!(tap_duration.as_millis() < 10, "Tap took {tap_duration:?}");

    // 3. Untap them
    let start = Instant::now();
    let untapped_id = battlefield
        .modify_state(tapped_id, &Qty::from(5), |s| s.tapped = false, gen_id())
        .expect("untap 5");
    let untap_duration = start.elapsed();
    assert!(
        untap_duration.as_millis() < 10,
        "Untap took {untap_duration:?}"
    );
    assert_eq!(untapped_id, gid);

    // 4. Move 1,000 to exile
    let start = Instant::now();
    let moved = battlefield
        .split_off(gid, &Qty::from(1_000), gen_id())
        .expect("split 1,000");
    exile.insert(moved.state, moved.qty, false, gen_id());
    let move_duration = start.elapsed();
    assert!(
        move_duration.as_millis() < 10,
        "Move took {move_duration:?}"
    );

    // 5. Pin one
    let start = Instant::now();
    let pinned_id = battlefield.pin(gid, gen_id()).expect("pin one");
    let pin_duration = start.elapsed();
    assert!(pin_duration.as_millis() < 10, "Pin took {pin_duration:?}");
    assert_ne!(pinned_id, gid);

    assert_eq!(
        battlefield.total_count(),
        Qty::from(1_000_000_000_000i64 - 1_000)
    );
    assert_eq!(exile.total_count(), Qty::from(1_000));
}
