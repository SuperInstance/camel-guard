//! Seeded trigger-table harness and fixture conversion.

use std::fs;
use std::path::Path;

use camel_cam_core::parse;
use camel_guard::adapter::action_id_table;
use camel_guard::trigger::{TableError, TriggerSpec, TriggerTable};

/// The literal seed of the seeded table generator.
pub const SEED: u64 = 0x5eed_0fc0_ffee_1234;

/// The number of seeded tables the acceptance criteria ask for.
pub const TABLES: u64 = 1_000;

/// The ticks per move used for the schedule check.
pub const TICKS_PER_MOVE: u32 = 400;

/// The splitmix64 generator used for the seeded tables.
pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

/// The outcome of the seeded table sweep.
#[derive(Clone, Copy, Debug)]
pub struct SeededOutcome {
    /// The number of tables generated.
    pub tables: u64,
    /// The number of trigger rows handed to the tables.
    pub triggers_offered: u64,
    /// The number of trigger rows the tables retained.
    pub triggers_retained: u64,
    /// The number of trigger rows that were lost.
    pub triggers_lost: u64,
    /// The number of tables whose length equals the number of offered rows.
    pub length_matches: u64,
    /// The number of tables that hold exactly the rows they were offered.
    pub row_multiset_equal: u64,
    /// The number of tables that regenerate into an identical table.
    pub regenerate_equal: u64,
    /// The number of tables whose text does not depend on the input order.
    pub order_independent: u64,
    /// The number of tables whose schedule holds exactly their own rows.
    pub schedule_identity: u64,
    /// The number of tables that rebuild identically three times.
    pub replay_identical: u64,
}

fn sort_rows(rows: &mut [TriggerSpec]) {
    rows.sort_unstable_by(|left, right| {
        (left.at_move, left.action_id, left.lead_ticks).cmp(&(
            right.at_move,
            right.action_id,
            right.lead_ticks,
        ))
    });
}

fn shuffle(rows: &mut [TriggerSpec], state: &mut u64) {
    let length = rows.len();
    if length < 2 {
        return;
    }
    for index in (1..length).rev() {
        let pick = (splitmix64(state) % (index as u64 + 1)) as usize;
        rows.swap(index, pick);
    }
}

/// Generates seeded tables and checks every retention property.
pub fn seeded_tables(count: u64, seed: u64) -> SeededOutcome {
    let mut outcome = SeededOutcome {
        tables: 0,
        triggers_offered: 0,
        triggers_retained: 0,
        triggers_lost: 0,
        length_matches: 0,
        row_multiset_equal: 0,
        regenerate_equal: 0,
        order_independent: 0,
        schedule_identity: 0,
        replay_identical: 0,
    };
    let mut state = seed;
    for _ in 0..count {
        let move_count = 1 + (splitmix64(&mut state) % 200) as u32;
        let max_lead_ticks = 1 + (splitmix64(&mut state) % 128) as i32;
        let wanted = (splitmix64(&mut state) % 21) as usize;
        let mut specs: Vec<TriggerSpec> = Vec::new();
        let mut attempts = 0usize;
        while specs.len() < wanted && attempts < 10_000 {
            attempts += 1;
            let at_move = (splitmix64(&mut state) % u64::from(move_count)) as u32;
            let action_id = (splitmix64(&mut state) % 8) as u8;
            if specs
                .iter()
                .any(|row| row.at_move == at_move && row.action_id == action_id)
            {
                continue;
            }
            let lead_ticks = -((splitmix64(&mut state) % (max_lead_ticks as u64 + 1)) as i32);
            specs.push(TriggerSpec {
                at_move,
                action_id,
                lead_ticks,
            });
        }

        let table =
            TriggerTable::new(move_count, max_lead_ticks, &specs).expect("seeded table must build");
        outcome.tables += 1;
        outcome.triggers_offered += specs.len() as u64;

        if table.len() == specs.len() {
            outcome.length_matches += 1;
        }
        outcome.triggers_retained += table.len() as u64;
        if table.len() < specs.len() {
            outcome.triggers_lost += (specs.len() - table.len()) as u64;
        }

        let mut offered = specs.clone();
        sort_rows(&mut offered);
        let mut retained = table.rows().to_vec();
        sort_rows(&mut retained);
        if offered == retained {
            outcome.row_multiset_equal += 1;
        }

        let regenerated = TriggerTable::new(move_count, max_lead_ticks, &table.regenerate_specs())
            .expect("regenerated table must build");
        if regenerated.rows() == table.rows() && regenerated.to_text() == table.to_text() {
            outcome.regenerate_equal += 1;
        }

        let mut shuffled = specs.clone();
        shuffle(&mut shuffled, &mut state);
        let reordered = TriggerTable::new(move_count, max_lead_ticks, &shuffled)
            .expect("shuffled table must build");
        if reordered.to_text() == table.to_text() {
            outcome.order_independent += 1;
        }

        let schedule = table.scheduled(TICKS_PER_MOVE);
        let mut scheduled_rows: Vec<TriggerSpec> = schedule
            .iter()
            .map(|entry| TriggerSpec {
                at_move: entry.at_move,
                action_id: entry.action_id,
                lead_ticks: entry.lead_ticks,
            })
            .collect();
        sort_rows(&mut scheduled_rows);
        let fire_ticks_match = schedule.iter().all(|entry| {
            entry.fire_tick
                == i64::from(entry.at_move) * i64::from(TICKS_PER_MOVE)
                    + i64::from(entry.lead_ticks)
        });
        if schedule.len() == table.len() && scheduled_rows == retained && fire_ticks_match {
            outcome.schedule_identity += 1;
        }

        let mut replays_match = true;
        for _ in 0..3 {
            let replay = TriggerTable::new(move_count, max_lead_ticks, &specs)
                .expect("replayed table must build");
            if replay.to_text() != table.to_text() {
                replays_match = false;
            }
        }
        if replays_match {
            outcome.replay_identical += 1;
        }
    }
    outcome
}

/// One invalid input and the error it must produce.
#[derive(Clone, Debug)]
pub struct InvalidCase {
    /// The move count of the table that is being built.
    pub move_count: u32,
    /// The maximum lead of the table that is being built.
    pub max_lead_ticks: i32,
    /// The offered trigger rows.
    pub specs: Vec<TriggerSpec>,
    /// The error the table must report.
    pub expected: TableError,
}

/// The invalid inputs, at least five per error kind.
pub fn invalid_cases() -> Vec<InvalidCase> {
    let mut cases = Vec::new();
    for at_move in [4u32, 5, 6, 7, 8] {
        cases.push(InvalidCase {
            move_count: 4,
            max_lead_ticks: 10,
            specs: vec![TriggerSpec {
                at_move,
                action_id: 0,
                lead_ticks: 0,
            }],
            expected: TableError::IndexOutOfRange(at_move),
        });
    }
    for lead_ticks in [1i32, 2, 11, -11, 100] {
        cases.push(InvalidCase {
            move_count: 4,
            max_lead_ticks: 10,
            specs: vec![TriggerSpec {
                at_move: 0,
                action_id: 0,
                lead_ticks,
            }],
            expected: TableError::LeadOutOfRange(lead_ticks),
        });
    }
    for (at_move, action_id) in [(0u32, 0u8), (1, 1), (2, 2), (0, 3), (3, 0)] {
        cases.push(InvalidCase {
            move_count: 4,
            max_lead_ticks: 10,
            specs: vec![
                TriggerSpec {
                    at_move,
                    action_id,
                    lead_ticks: 0,
                },
                TriggerSpec {
                    at_move,
                    action_id,
                    lead_ticks: -5,
                },
            ],
            expected: TableError::Duplicate { at_move, action_id },
        });
    }
    cases
}

/// Runs every invalid case and counts the rejections.
pub fn run_invalid_cases() -> (u64, u64) {
    let cases = invalid_cases();
    let mut rejected = 0u64;
    for case in &cases {
        let result = TriggerTable::new(case.move_count, case.max_lead_ticks, &case.specs);
        match result {
            Err(error) if error == case.expected => rejected += 1,
            _ => {}
        }
    }
    (cases.len() as u64, rejected)
}

/// Builds a table with ten triggers at ten distinct moves.
pub fn distinct_move_table() -> (usize, usize) {
    let specs: Vec<TriggerSpec> = (0..10u32)
        .map(|at_move| TriggerSpec {
            at_move,
            action_id: (at_move % 8) as u8,
            lead_ticks: -(at_move as i32),
        })
        .collect();
    let table = TriggerTable::new(16, 32, &specs).expect("distinct-move table must build");
    (specs.len(), table.len())
}

/// The outcome of the fixture conversion.
#[derive(Clone, Copy, Debug)]
pub struct FixtureOutcome {
    /// The number of fixture files found.
    pub fixtures_total: u64,
    /// The number of fixtures that parsed.
    pub fixtures_parsed: u64,
    /// The number of fixtures that converted without losing a trigger.
    pub fixtures_converted: u64,
    /// The number of fixtures that failed to convert.
    pub fixtures_failed: u64,
    /// The number of trigger rows in the fixtures.
    pub triggers_total: u64,
    /// The number of trigger rows lost during the conversion.
    pub triggers_lost: u64,
    /// The number of distinct action names seen in the fixtures.
    pub action_names: u64,
}

/// Converts every valid fixture into a trigger table.
pub fn convert_fixtures() -> FixtureOutcome {
    let mut outcome = FixtureOutcome {
        fixtures_total: 0,
        fixtures_parsed: 0,
        fixtures_converted: 0,
        fixtures_failed: 0,
        triggers_total: 0,
        triggers_lost: 0,
        action_names: 0,
    };
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/valid");
    let mut paths: Vec<std::path::PathBuf> = match fs::read_dir(&directory) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                path.extension()
                    .map(|extension| extension == "pair")
                    .unwrap_or(false)
            })
            .collect(),
        Err(_) => return outcome,
    };
    paths.sort();

    let mut names: Vec<String> = Vec::new();
    let mut pairs: Vec<camel_cam_core::ParsedPair> = Vec::new();
    for path in &paths {
        outcome.fixtures_total += 1;
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => {
                outcome.fixtures_failed += 1;
                continue;
            }
        };
        match parse(&text) {
            Ok(parsed) => {
                outcome.fixtures_parsed += 1;
                for trigger in &parsed.pair.triggers {
                    names.push(trigger.action.clone());
                }
                pairs.push(parsed);
            }
            Err(_) => outcome.fixtures_failed += 1,
        }
    }

    names.sort();
    names.dedup();
    outcome.action_names = names.len() as u64;
    let name_refs: Vec<&str> = names.iter().map(|name| name.as_str()).collect();
    let (_table, lookup) = action_id_table(&name_refs);

    for parsed in &pairs {
        let specs: Vec<TriggerSpec> = parsed
            .pair
            .triggers
            .iter()
            .map(|trigger| TriggerSpec {
                at_move: trigger.at_move,
                action_id: lookup(&trigger.action),
                lead_ticks: trigger.lead_ticks,
            })
            .collect();
        outcome.triggers_total += specs.len() as u64;
        let move_count = parsed.pair.moves.len() as u32;
        match TriggerTable::new(move_count, parsed.limits.max_lead_ticks, &specs) {
            Ok(table) if table.len() == specs.len() => outcome.fixtures_converted += 1,
            Ok(table) => {
                outcome.fixtures_failed += 1;
                outcome.triggers_lost += (specs.len() - table.len()) as u64;
            }
            Err(_) => {
                outcome.fixtures_failed += 1;
                outcome.triggers_lost += specs.len() as u64;
            }
        }
    }
    outcome
}
