//! Host stress harness for the guard components.
//!
//! A writer thread publishes a long run of snapshots while a reader thread
//! reads them concurrently. A read is *torn* when the value it observed was
//! never published: for the seqlock that means a ready mask that does not
//! belong to the epoch it was read with, for the single-word cell the same
//! check on the packed pair.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use camel_guard::guard::GuardCell;
use camel_guard::snapshot::{SeqGuard, Snapshot};

/// The number of snapshots the writer publishes per run.
pub const PUBLISHES: u64 = 1_000_000;

/// The minimum number of accepted reads a run must collect.
pub const MIN_READS: u64 = 100_000;

/// The odd multiplier that makes the epoch-to-mask mapping a bijection.
const MASK_MULTIPLIER: u64 = 0x9e37_79b9_7f4a_7c15;

/// The odd multiplier of the 16-bit epoch-to-mask mapping.
const MASK_MULTIPLIER32: u32 = 0x9e37_79b9;

/// The ready mask derived from a 32-bit epoch.
///
/// The mapping multiplies by an odd constant, so it is injective: two
/// different epochs never share a mask. Epoch 0 maps to mask 0, which is the
/// state both guards start in.
pub fn mask_of_epoch32(epoch: u32) -> u64 {
    u64::from(epoch).wrapping_mul(MASK_MULTIPLIER)
}

/// The ready mask derived from a 16-bit epoch.
pub fn mask_of_epoch16(epoch: u16) -> u32 {
    u32::from(epoch).wrapping_mul(MASK_MULTIPLIER32)
}

/// The outcome of one stress run.
#[derive(Clone, Copy, Debug)]
pub struct StressOutcome {
    /// The component that was stressed.
    pub component: &'static str,
    /// The number of snapshots the writer published.
    pub publishes: u64,
    /// The number of reads that returned a value.
    pub reads_accepted: u64,
    /// The number of accepted reads that were never published.
    pub torn_accepted: u64,
    /// The number of reads that returned `None`.
    pub none_returns: u64,
}

/// Stresses the seqlock with one writer and one reader thread.
pub fn run_seq_guard() -> StressOutcome {
    let guard = Arc::new(SeqGuard::new());
    let done = Arc::new(AtomicBool::new(false));

    let writer_guard = Arc::clone(&guard);
    let writer_done = Arc::clone(&done);
    let writer = thread::spawn(move || {
        for index in 1..=PUBLISHES {
            let epoch = index as u32;
            writer_guard.publish(&Snapshot::new(epoch, mask_of_epoch32(epoch)));
        }
        writer_done.store(true, Ordering::Release);
    });

    let reader_guard = Arc::clone(&guard);
    let reader_done = Arc::clone(&done);
    let reader = thread::spawn(move || {
        let mut accepted = 0u64;
        let mut torn = 0u64;
        let mut none = 0u64;
        loop {
            match reader_guard.read() {
                Some(snapshot) => {
                    accepted += 1;
                    if snapshot.ready_mask != mask_of_epoch32(snapshot.epoch) {
                        torn += 1;
                    }
                }
                None => none += 1,
            }
            if accepted >= MIN_READS && reader_done.load(Ordering::Acquire) {
                break;
            }
        }
        (accepted, torn, none)
    });

    writer.join().expect("writer thread panicked");
    let (accepted, torn, none) = reader.join().expect("reader thread panicked");
    StressOutcome {
        component: "seq_guard",
        publishes: PUBLISHES,
        reads_accepted: accepted,
        torn_accepted: torn,
        none_returns: none,
    }
}

/// Stresses the single-word guard cell with one writer and one reader thread.
pub fn run_guard_cell() -> StressOutcome {
    let cell = Arc::new(GuardCell::new());
    let done = Arc::new(AtomicBool::new(false));

    let writer_cell = Arc::clone(&cell);
    let writer_done = Arc::clone(&done);
    let writer = thread::spawn(move || {
        for index in 1..=PUBLISHES {
            let epoch = index as u16;
            writer_cell.publish(epoch, mask_of_epoch16(epoch));
        }
        writer_done.store(true, Ordering::Release);
    });

    let reader_cell = Arc::clone(&cell);
    let reader_done = Arc::clone(&done);
    let reader = thread::spawn(move || {
        let mut accepted = 0u64;
        let mut torn = 0u64;
        let mut none = 0u64;
        loop {
            match reader_cell.read() {
                Some((epoch, mask)) => {
                    accepted += 1;
                    if mask != mask_of_epoch16(epoch) {
                        torn += 1;
                    }
                }
                None => none += 1,
            }
            if accepted >= MIN_READS && reader_done.load(Ordering::Acquire) {
                break;
            }
        }
        (accepted, torn, none)
    });

    writer.join().expect("writer thread panicked");
    let (accepted, torn, none) = reader.join().expect("reader thread panicked");
    StressOutcome {
        component: "guard_cell",
        publishes: PUBLISHES,
        reads_accepted: accepted,
        torn_accepted: torn,
        none_returns: none,
    }
}

/// Runs the whole stress suite: two runs over both components.
pub fn run_all() -> Vec<StressOutcome> {
    let mut outcomes = Vec::new();
    for _ in 0..2 {
        outcomes.push(run_seq_guard());
        outcomes.push(run_guard_cell());
    }
    outcomes
}
