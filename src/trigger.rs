//! Explicit T-minus trigger table.
//!
//! The rejected "min-tick" design kept only the earliest pending tick, so
//! 10 triggers over 1024 subsets collapsed to 11 distinct states (98.93% of
//! the trigger identity lost). This table keeps every row it is given:
//! `(move, action, lead_ticks)` triples are retained, sorted deterministically,
//! scheduled deterministically, and can be regenerated from the table itself.
//!
//! A lead is a T-minus offset: it is zero or negative, and the fire tick of a
//! row is `at_move * ticks_per_move + lead_ticks`.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// One trigger row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerSpec {
    /// Index of the move the trigger fires at.
    pub at_move: u32,
    /// Id of the action to run.
    pub action_id: u8,
    /// Lead in ticks relative to the move; zero or negative.
    pub lead_ticks: i32,
}

/// Why a trigger table could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableError {
    /// The move index is not below the move count of the table.
    IndexOutOfRange(u32),
    /// The lead is positive or below the allowed maximum lead.
    LeadOutOfRange(i32),
    /// The same `(at_move, action_id)` pair appears twice.
    Duplicate {
        /// The move index of the duplicate row.
        at_move: u32,
        /// The action id of the duplicate row.
        action_id: u8,
    },
}

/// A trigger scheduled at an absolute tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scheduled {
    /// The absolute tick at which the trigger fires.
    pub fire_tick: i64,
    /// Index of the move the trigger fires at.
    pub at_move: u32,
    /// Id of the action to run.
    pub action_id: u8,
    /// Lead in ticks relative to the move.
    pub lead_ticks: i32,
}

/// A table of T-minus triggers, one row per trigger.
///
/// The table retains every row it was given; it never collapses two triggers
/// into one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerTable {
    move_count: u32,
    max_lead_ticks: i32,
    rows: Vec<TriggerSpec>,
}

impl TriggerTable {
    /// Builds a table from `specs`.
    ///
    /// Rejects a row whose `at_move` is not below `move_count`, whose
    /// `lead_ticks` is positive or below `-max_lead_ticks`, and a second
    /// row with the same `(at_move, action_id)` pair.
    pub fn new(
        move_count: u32,
        max_lead_ticks: i32,
        specs: &[TriggerSpec],
    ) -> Result<Self, TableError> {
        let mut rows: Vec<TriggerSpec> = Vec::with_capacity(specs.len());
        for spec in specs {
            if spec.at_move >= move_count {
                return Err(TableError::IndexOutOfRange(spec.at_move));
            }
            let minimum_lead = max_lead_ticks.saturating_neg();
            if spec.lead_ticks > 0 || spec.lead_ticks < minimum_lead {
                return Err(TableError::LeadOutOfRange(spec.lead_ticks));
            }
            if rows
                .iter()
                .any(|row| row.at_move == spec.at_move && row.action_id == spec.action_id)
            {
                return Err(TableError::Duplicate {
                    at_move: spec.at_move,
                    action_id: spec.action_id,
                });
            }
            rows.push(*spec);
        }
        rows.sort_unstable_by(|left, right| {
            (left.at_move, left.action_id, left.lead_ticks).cmp(&(
                right.at_move,
                right.action_id,
                right.lead_ticks,
            ))
        });
        Ok(Self {
            move_count,
            max_lead_ticks,
            rows,
        })
    }

    /// The number of retained trigger rows.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the table holds no rows.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The retained rows, sorted by `(at_move, action_id, lead_ticks)`.
    pub fn rows(&self) -> &[TriggerSpec] {
        &self.rows
    }

    /// The move count this table was built for.
    pub fn move_count(&self) -> u32 {
        self.move_count
    }

    /// The maximum absolute lead this table was built for.
    pub fn max_lead_ticks(&self) -> i32 {
        self.max_lead_ticks
    }

    /// The table as text, one `<at_move> <action_id> <lead_ticks>` row per
    /// line, each line terminated by a line feed.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for row in &self.rows {
            let at_move = row.at_move;
            let action_id = row.action_id;
            let lead_ticks = row.lead_ticks;
            text.push_str(&format!(
                "{at_move} {action_id} {lead_ticks}
"
            ));
        }
        text
    }

    /// The schedule of this table for `ticks_per_move` ticks per move.
    ///
    /// Rows are sorted by `(fire_tick, at_move, action_id, lead_ticks)`.
    pub fn scheduled(&self, ticks_per_move: u32) -> Vec<Scheduled> {
        let mut schedule: Vec<Scheduled> = self
            .rows
            .iter()
            .map(|row| Scheduled {
                fire_tick: row.at_move as i64 * ticks_per_move as i64 + row.lead_ticks as i64,
                at_move: row.at_move,
                action_id: row.action_id,
                lead_ticks: row.lead_ticks,
            })
            .collect();
        schedule.sort_unstable_by(|left, right| {
            (
                left.fire_tick,
                left.at_move,
                left.action_id,
                left.lead_ticks,
            )
                .cmp(&(
                    right.fire_tick,
                    right.at_move,
                    right.action_id,
                    right.lead_ticks,
                ))
        });
        schedule
    }

    /// The trigger rows needed to rebuild this table.
    ///
    /// Feeding the result back to [`TriggerTable::new`] with the same move
    /// count and maximum lead yields an identical table.
    pub fn regenerate_specs(&self) -> Vec<TriggerSpec> {
        self.rows.clone()
    }
}
