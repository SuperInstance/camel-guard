//! Evidence emitter: runs every measurement and serialises it.
//!
//! The measurements themselves live in `tests/common`; this file turns them
//! into the machine-readable fragment that `camel/tools/p5_guard_report.py`
//! merges into `camel/results/p5-guard.json`. Set `CAMEL_GUARD_JSON` to the
//! path the fragment is written to; without it the file only asserts.

mod common;

use std::fs;

use common::{model, stress, trigger};

/// The attempt budget of the retry-augmented model.
const RETRY_ATTEMPTS: u32 = 4;

fn json_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            control if (control as u32) < 0x20 => {
                escaped.push_str(&format!("\\u{:04x}", control as u32));
            }
            other => escaped.push(other),
        }
    }
    escaped
}

fn measurements() -> String {
    let two_word = model::two_word_model();
    let seq = model::seq_guard_model();
    let retry = model::seq_guard_retry_model(RETRY_ATTEMPTS);
    let cell = model::guard_cell_model();
    let seeded = trigger::seeded_tables(trigger::TABLES, trigger::SEED);
    let (invalid_cases, invalid_rejected) = trigger::run_invalid_cases();
    let (distinct_offered, distinct_retained) = trigger::distinct_move_table();
    let fixtures = trigger::convert_fixtures();
    let runs = stress::run_all();

    let mut per_run = String::new();
    for (index, run) in runs.iter().enumerate() {
        if index > 0 {
            per_run.push_str(",\n");
        }
        per_run.push_str(&format!(
            "    {{\"component\": \"{}\", \"publishes\": {}, \"reads_accepted\": {}, \"torn_accepted\": {}, \"none_returns\": {}}}",
            json_escape(run.component),
            run.publishes,
            run.reads_accepted,
            run.torn_accepted,
            run.none_returns
        ));
    }

    format!(
        r#"{{
  "fixture_conversion": {{
    "action_names": {action_names},
    "fixtures_converted": {fixtures_converted},
    "fixtures_failed": {fixtures_failed},
    "fixtures_parsed": {fixtures_parsed},
    "fixtures_total": {fixtures_total},
    "triggers_lost": {fixture_triggers_lost},
    "triggers_total": {fixture_triggers_total}
  }},
  "interleavings": {{
    "guard_cell": {{"interleavings": {cell_interleavings}, "torn": {cell_torn}}},
    "seq_guard": {{"accepted": {seq_accepted}, "accepted_torn": {seq_torn}, "distinct_accepted": {seq_distinct}, "interleavings": {seq_interleavings}}},
    "seq_guard_retry": {{"accepted": {retry_accepted}, "accepted_torn": {retry_torn}, "gave_up": {retry_gave_up}, "leaves": {retry_leaves}, "max_attempts": {retry_attempts}}},
    "two_word_sanity": {{"consistent_new": {two_new}, "consistent_old": {two_old}, "interleavings": {two_interleavings}, "torn": {two_torn}}}
  }},
  "stress": {{
    "publishes_per_run": {publishes},
    "runs": {runs},
    "per_run": [
{per_run}
    ]
  }},
  "trigger_table": {{
    "distinct_move_rows_retained": {distinct_retained},
    "distinct_move_triggers": {distinct_offered},
    "invalid_cases": {invalid_cases},
    "invalid_rejected": {invalid_rejected},
    "length_matches": {length_matches},
    "order_independent": {order_independent},
    "replay_identical": {replay_identical},
    "regenerate_equal": {regenerate_equal},
    "row_multiset_equal": {row_multiset_equal},
    "schedule_identity": {schedule_identity},
    "tables": {tables},
    "triggers_lost": {triggers_lost},
    "triggers_offered": {triggers_offered},
    "triggers_retained": {triggers_retained}
  }}
}}"#,
        action_names = fixtures.action_names,
        fixtures_converted = fixtures.fixtures_converted,
        fixtures_failed = fixtures.fixtures_failed,
        fixtures_parsed = fixtures.fixtures_parsed,
        fixtures_total = fixtures.fixtures_total,
        fixture_triggers_lost = fixtures.triggers_lost,
        fixture_triggers_total = fixtures.triggers_total,
        cell_interleavings = cell.interleavings,
        cell_torn = cell.torn,
        seq_accepted = seq.accepted,
        seq_torn = seq.accepted_torn,
        seq_distinct = seq.distinct_accepted,
        seq_interleavings = seq.interleavings,
        retry_accepted = retry.accepted,
        retry_torn = retry.accepted_torn,
        retry_gave_up = retry.gave_up,
        retry_leaves = retry.leaves,
        retry_attempts = retry.max_attempts,
        two_new = two_word.consistent_new,
        two_old = two_word.consistent_old,
        two_interleavings = two_word.interleavings,
        two_torn = two_word.torn,
        publishes = stress::PUBLISHES,
        runs = runs.len() / 2,
        per_run = per_run,
        distinct_offered = distinct_offered,
        distinct_retained = distinct_retained,
        invalid_cases = invalid_cases,
        invalid_rejected = invalid_rejected,
        length_matches = seeded.length_matches,
        order_independent = seeded.order_independent,
        replay_identical = seeded.replay_identical,
        regenerate_equal = seeded.regenerate_equal,
        row_multiset_equal = seeded.row_multiset_equal,
        schedule_identity = seeded.schedule_identity,
        tables = seeded.tables,
        triggers_lost = seeded.triggers_lost,
        triggers_offered = seeded.triggers_offered,
        triggers_retained = seeded.triggers_retained
    )
}

#[test]
fn every_measurement_holds_its_threshold() {
    let two_word = model::two_word_model();
    assert_eq!(two_word.interleavings, 6);
    assert_eq!(two_word.torn, 2);

    let seq = model::seq_guard_model();
    assert_eq!(seq.interleavings, 252);
    assert_eq!(seq.accepted_torn, 0);
    assert!(seq.accepted > 0);

    let retry = model::seq_guard_retry_model(RETRY_ATTEMPTS);
    assert_eq!(retry.accepted_torn, 0);
    assert!(retry.accepted > 0);

    let cell = model::guard_cell_model();
    assert_eq!(cell.interleavings, 2);
    assert_eq!(cell.torn, 0);

    let seeded = trigger::seeded_tables(trigger::TABLES, trigger::SEED);
    assert_eq!(seeded.triggers_lost, 0);
    assert_eq!(seeded.length_matches, trigger::TABLES);
    assert_eq!(seeded.row_multiset_equal, trigger::TABLES);
    assert_eq!(seeded.regenerate_equal, trigger::TABLES);
    assert_eq!(seeded.order_independent, trigger::TABLES);
    assert_eq!(seeded.schedule_identity, trigger::TABLES);
    assert_eq!(seeded.replay_identical, trigger::TABLES);

    let (invalid_cases, invalid_rejected) = trigger::run_invalid_cases();
    assert_eq!(invalid_cases, 15);
    assert_eq!(invalid_rejected, invalid_cases);

    let (distinct_offered, distinct_retained) = trigger::distinct_move_table();
    assert_eq!(distinct_offered, 10);
    assert_eq!(distinct_retained, 10);

    let fixtures = trigger::convert_fixtures();
    assert!(fixtures.fixtures_total > 0);
    assert_eq!(fixtures.fixtures_failed, 0);
    assert_eq!(fixtures.fixtures_converted, fixtures.fixtures_total);
    assert_eq!(fixtures.triggers_lost, 0);

    for run in stress::run_all() {
        assert_eq!(
            run.torn_accepted, 0,
            "{} accepted a torn read",
            run.component
        );
        assert!(
            run.reads_accepted >= stress::MIN_READS,
            "{} collected only {} accepted reads",
            run.component,
            run.reads_accepted
        );
    }
}

#[test]
fn measurements_are_written_when_asked() {
    let json = measurements();
    let path = match std::env::var("CAMEL_GUARD_JSON") {
        Ok(path) => path,
        Err(_) => return,
    };
    if let Some(parent) = std::path::Path::new(&path).parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, json).expect("measurement fragment must be writable");
}
