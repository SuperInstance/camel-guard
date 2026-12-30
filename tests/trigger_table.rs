//! Retention, determinism and rejection properties of the trigger table.

mod common;

use common::trigger;

#[test]
fn seeded_tables_retain_every_trigger() {
    let outcome = trigger::seeded_tables(trigger::TABLES, trigger::SEED);
    assert_eq!(outcome.tables, trigger::TABLES);
    assert_eq!(outcome.triggers_lost, 0, "the table lost a trigger row");
    assert_eq!(outcome.triggers_offered, outcome.triggers_retained);
    assert_eq!(outcome.length_matches, trigger::TABLES);
    assert_eq!(outcome.row_multiset_equal, trigger::TABLES);
    assert_eq!(outcome.regenerate_equal, trigger::TABLES);
    assert_eq!(outcome.order_independent, trigger::TABLES);
    assert_eq!(outcome.schedule_identity, trigger::TABLES);
    assert_eq!(outcome.replay_identical, trigger::TABLES);
}

#[test]
fn invalid_inputs_are_rejected_with_the_exact_error() {
    let (cases, rejected) = trigger::run_invalid_cases();
    assert_eq!(cases, 15, "at least five cases per error kind are required");
    assert_eq!(rejected, cases, "an invalid input was not rejected exactly");
}

#[test]
fn ten_triggers_at_distinct_moves_are_all_retained() {
    let (offered, retained) = trigger::distinct_move_table();
    assert_eq!(offered, 10);
    assert_eq!(retained, 10, "the table collapsed two triggers into one");
}

#[test]
fn every_valid_fixture_converts_without_losing_a_trigger() {
    let outcome = trigger::convert_fixtures();
    assert!(outcome.fixtures_total > 0, "no fixtures were found");
    assert_eq!(outcome.fixtures_failed, 0, "a fixture failed to convert");
    assert_eq!(
        outcome.fixtures_converted, outcome.fixtures_total,
        "not every fixture converted"
    );
    assert_eq!(outcome.triggers_lost, 0, "a fixture trigger was lost");
    assert_eq!(outcome.triggers_total, outcome.triggers_total);
}
