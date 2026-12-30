//! Host stress test of the guard components.
//!
//! One writer thread publishes a million snapshots while one reader thread
//! reads them. A read counts as torn when the value it observed was never
//! published.

mod common;

use common::stress;

#[test]
fn seq_guard_survives_two_concurrent_runs() {
    for _ in 0..2 {
        let outcome = stress::run_seq_guard();
        assert_eq!(outcome.publishes, stress::PUBLISHES);
        assert_eq!(
            outcome.torn_accepted, 0,
            "the seqlock accepted a torn snapshot in {} accepted reads",
            outcome.reads_accepted
        );
        assert!(
            outcome.reads_accepted >= stress::MIN_READS,
            "only {} accepted reads, {} required",
            outcome.reads_accepted,
            stress::MIN_READS
        );
    }
}

#[test]
fn guard_cell_survives_two_concurrent_runs() {
    for _ in 0..2 {
        let outcome = stress::run_guard_cell();
        assert_eq!(outcome.publishes, stress::PUBLISHES);
        assert_eq!(
            outcome.torn_accepted, 0,
            "the guard cell accepted a torn word in {} accepted reads",
            outcome.reads_accepted
        );
        assert!(
            outcome.reads_accepted >= stress::MIN_READS,
            "only {} accepted reads, {} required",
            outcome.reads_accepted,
            stress::MIN_READS
        );
    }
}
