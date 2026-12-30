//! Operation-level interleaving models for the guard components.
//!
//! Every model enumerates *all* linear extensions of a writer chain and a
//! reader chain and simulates them, so the result is exhaustive rather than
//! sampled.

use camel_guard::guard::GuardWord;
use camel_guard::snapshot::tag64;

/// The epoch the modelled writer publishes.
pub const MODEL_EPOCH: u32 = 1;

/// The ready mask the modelled writer publishes.
pub const MODEL_MASK: u64 = 0x0123_4567_89ab_cdef;

/// Enumerates every interleaving of two operation chains.
///
/// The order inside each chain is preserved; the chains may be interleaved
/// in any way that keeps that order.
pub fn interleave<T: Copy>(left: &[T], right: &[T]) -> Vec<Vec<T>> {
    let mut orders = Vec::new();
    let mut current = Vec::new();
    merge(left, right, 0, 0, &mut current, &mut orders);
    orders
}

fn merge<T: Copy>(
    left: &[T],
    right: &[T],
    left_index: usize,
    right_index: usize,
    current: &mut Vec<T>,
    orders: &mut Vec<Vec<T>>,
) {
    if left_index == left.len() && right_index == right.len() {
        orders.push(current.clone());
        return;
    }
    if left_index < left.len() {
        current.push(left[left_index]);
        merge(left, right, left_index + 1, right_index, current, orders);
        current.pop();
    }
    if right_index < right.len() {
        current.push(right[right_index]);
        merge(left, right, left_index, right_index + 1, current, orders);
        current.pop();
    }
}

/// The outcome of the two-separate-atomics model.
#[derive(Clone, Copy, Debug)]
pub struct TwoWordOutcome {
    /// The number of interleavings enumerated.
    pub interleavings: usize,
    /// The number of interleavings in which the reader saw a mixture.
    pub torn: usize,
    /// The number of interleavings in which the reader saw both new values.
    pub consistent_new: usize,
    /// The number of interleavings in which the reader saw both old values.
    pub consistent_old: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TwoWordOp {
    WriteMask,
    WriteTag,
    ReadMask,
    ReadTag,
}

/// Models the rejected design: two separate atomics with no consistency tag.
///
/// The reader loads the ready mask and then the receipt tag; the writer
/// stores the mask and then the tag. A tear is a reader that observed the
/// new mask with the old tag or the old mask with the new tag.
pub fn two_word_model() -> TwoWordOutcome {
    let writer = [TwoWordOp::WriteMask, TwoWordOp::WriteTag];
    let reader = [TwoWordOp::ReadMask, TwoWordOp::ReadTag];
    let mut outcome = TwoWordOutcome {
        interleavings: 0,
        torn: 0,
        consistent_new: 0,
        consistent_old: 0,
    };
    for order in interleave(&writer, &reader) {
        let mut mask_written = false;
        let mut tag_written = false;
        let mut read_mask: Option<bool> = None;
        let mut read_tag: Option<bool> = None;
        for op in order {
            match op {
                TwoWordOp::WriteMask => mask_written = true,
                TwoWordOp::WriteTag => tag_written = true,
                TwoWordOp::ReadMask => read_mask = Some(mask_written),
                TwoWordOp::ReadTag => read_tag = Some(tag_written),
            }
        }
        outcome.interleavings += 1;
        match (read_mask, read_tag) {
            (Some(true), Some(true)) => outcome.consistent_new += 1,
            (Some(false), Some(false)) => outcome.consistent_old += 1,
            _ => outcome.torn += 1,
        }
    }
    outcome
}

/// The outcome of the seqlock model.
#[derive(Clone, Copy, Debug)]
pub struct SeqOutcome {
    /// The number of interleavings enumerated.
    pub interleavings: usize,
    /// The number of interleavings whose reader accepted a snapshot.
    pub accepted: usize,
    /// The number of accepted snapshots that were never published.
    pub accepted_torn: usize,
    /// The number of distinct accepted snapshots.
    pub distinct_accepted: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GuardOp {
    SeqOdd,
    WriteEpoch,
    WriteMask,
    WriteTag,
    SeqEven,
    ReadSeq1,
    ReadEpoch,
    ReadMask,
    ReadTag,
    ReadSeq2,
}

#[derive(Clone, Copy, Debug)]
struct GuardState {
    seq: u32,
    epoch: u32,
    mask: u64,
    tag: u64,
}

/// The snapshots the modelled guard can legitimately hold.
fn published_snapshots() -> [(u32, u64, u64); 2] {
    [
        (0, 0, tag64(0, 0)),
        (MODEL_EPOCH, MODEL_MASK, tag64(MODEL_EPOCH, MODEL_MASK)),
    ]
}

/// Models one read attempt of the seqlock over all interleavings.
///
/// Writer chain: `[seq odd, epoch, mask, tag, seq even]`.
/// Reader chain: `[seq1, epoch, mask, tag, seq2]`.
pub fn seq_guard_model() -> SeqOutcome {
    let writer = [
        GuardOp::SeqOdd,
        GuardOp::WriteEpoch,
        GuardOp::WriteMask,
        GuardOp::WriteTag,
        GuardOp::SeqEven,
    ];
    let reader = [
        GuardOp::ReadSeq1,
        GuardOp::ReadEpoch,
        GuardOp::ReadMask,
        GuardOp::ReadTag,
        GuardOp::ReadSeq2,
    ];
    let mut outcome = SeqOutcome {
        interleavings: 0,
        accepted: 0,
        accepted_torn: 0,
        distinct_accepted: 0,
    };
    let mut distinct: Vec<(u32, u64, u64)> = Vec::new();
    for order in interleave(&writer, &reader) {
        let mut state = GuardState {
            seq: 0,
            epoch: 0,
            mask: 0,
            tag: tag64(0, 0),
        };
        let mut first = 0u32;
        let mut second = 0u32;
        let mut epoch = 0u32;
        let mut mask = 0u64;
        let mut tag = 0u64;
        for op in order {
            match op {
                GuardOp::SeqOdd => state.seq = 1,
                GuardOp::WriteEpoch => state.epoch = MODEL_EPOCH,
                GuardOp::WriteMask => state.mask = MODEL_MASK,
                GuardOp::WriteTag => state.tag = tag64(MODEL_EPOCH, MODEL_MASK),
                GuardOp::SeqEven => state.seq = 2,
                GuardOp::ReadSeq1 => first = state.seq,
                GuardOp::ReadEpoch => epoch = state.epoch,
                GuardOp::ReadMask => mask = state.mask,
                GuardOp::ReadTag => tag = state.tag,
                GuardOp::ReadSeq2 => second = state.seq,
            }
        }
        outcome.interleavings += 1;
        let accepted = first == second && first % 2 == 0 && tag64(epoch, mask) == tag;
        if accepted {
            outcome.accepted += 1;
            if !published_snapshots().contains(&(epoch, mask, tag)) {
                outcome.accepted_torn += 1;
            }
            if !distinct.contains(&(epoch, mask, tag)) {
                distinct.push((epoch, mask, tag));
            }
        }
    }
    outcome.distinct_accepted = distinct.len();
    outcome
}

/// The outcome of the retry-augmented seqlock model.
#[derive(Clone, Copy, Debug)]
pub struct RetryOutcome {
    /// The number of leaves of the explored state space.
    pub leaves: usize,
    /// The number of leaves in which the reader accepted a snapshot.
    pub accepted: usize,
    /// The number of accepted snapshots that were never published.
    pub accepted_torn: usize,
    /// The number of leaves in which the reader exhausted its attempts.
    pub gave_up: usize,
    /// The attempt budget of the reader.
    pub max_attempts: u32,
}

#[derive(Clone, Copy, Debug)]
struct ReaderState {
    phase: u8,
    attempt: u32,
    first: u32,
    epoch: u32,
    mask: u64,
    tag: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReaderDone {
    Running,
    Accepted,
    GaveUp,
}

fn apply_writer(state: &mut GuardState, index: usize) {
    match index {
        0 => state.seq = 1,
        1 => state.epoch = MODEL_EPOCH,
        2 => state.mask = MODEL_MASK,
        3 => state.tag = tag64(MODEL_EPOCH, MODEL_MASK),
        _ => state.seq = 2,
    }
}

fn step_reader(
    reader: &ReaderState,
    state: &GuardState,
    max_attempts: u32,
) -> (ReaderState, ReaderDone) {
    let mut next = *reader;
    match reader.phase {
        0 => {
            next.first = state.seq;
            if state.seq % 2 != 0 {
                next.attempt += 1;
                if next.attempt >= max_attempts {
                    return (next, ReaderDone::GaveUp);
                }
                next.phase = 0;
            } else {
                next.phase = 1;
            }
        }
        1 => {
            next.epoch = state.epoch;
            next.phase = 2;
        }
        2 => {
            next.mask = state.mask;
            next.phase = 3;
        }
        3 => {
            next.tag = state.tag;
            next.phase = 4;
        }
        _ => {
            let second = state.seq;
            let consistent = next.first == second
                && next.first % 2 == 0
                && tag64(next.epoch, next.mask) == next.tag;
            if consistent {
                return (next, ReaderDone::Accepted);
            }
            next.attempt += 1;
            if next.attempt >= max_attempts {
                return (next, ReaderDone::GaveUp);
            }
            next.phase = 0;
        }
    }
    (next, ReaderDone::Running)
}

fn explore(
    state: &GuardState,
    writer_index: usize,
    reader: ReaderState,
    done: ReaderDone,
    outcome: &mut RetryOutcome,
    max_attempts: u32,
) {
    match done {
        ReaderDone::Running => {
            if writer_index < 5 {
                let mut next = *state;
                apply_writer(&mut next, writer_index);
                explore(&next, writer_index + 1, reader, done, outcome, max_attempts);
            }
            let (next_reader, next_done) = step_reader(&reader, state, max_attempts);
            match next_done {
                ReaderDone::Accepted => {
                    outcome.accepted += 1;
                    if !published_snapshots().contains(&(
                        next_reader.epoch,
                        next_reader.mask,
                        next_reader.tag,
                    )) {
                        outcome.accepted_torn += 1;
                    }
                }
                ReaderDone::GaveUp => outcome.gave_up += 1,
                ReaderDone::Running => {}
            }
            explore(
                state,
                writer_index,
                next_reader,
                next_done,
                outcome,
                max_attempts,
            );
        }
        _ => outcome.leaves += 1,
    }
}

/// Models the seqlock with the real retry loop of the implementation.
///
/// The reader may take up to `max_attempts` attempts; every attempt is
/// simulated exactly as the implementation performs it. With
/// `max_attempts = 1` the model reduces to the single-attempt model and
/// reproduces its numbers.
pub fn seq_guard_retry_model(max_attempts: u32) -> RetryOutcome {
    let mut outcome = RetryOutcome {
        leaves: 0,
        accepted: 0,
        accepted_torn: 0,
        gave_up: 0,
        max_attempts,
    };
    let state = GuardState {
        seq: 0,
        epoch: 0,
        mask: 0,
        tag: tag64(0, 0),
    };
    let reader = ReaderState {
        phase: 0,
        attempt: 0,
        first: 0,
        epoch: 0,
        mask: 0,
        tag: 0,
    };
    explore(
        &state,
        0,
        reader,
        ReaderDone::Running,
        &mut outcome,
        max_attempts,
    );
    outcome
}

/// The outcome of the single-word cell model.
#[derive(Clone, Copy, Debug)]
pub struct CellOutcome {
    /// The number of interleavings enumerated.
    pub interleavings: usize,
    /// The number of interleavings in which the reader saw a torn word.
    pub torn: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellOp {
    Store,
    Load,
}

/// Models the single-word guard cell over all interleavings.
///
/// The writer stores the whole 64-bit word at once, so the reader either
/// sees the previous word or the next one.
pub fn guard_cell_model() -> CellOutcome {
    let writer = [CellOp::Store];
    let reader = [CellOp::Load];
    let initial = GuardWord::encode(0, 0).bits();
    let published = GuardWord::encode(MODEL_EPOCH as u16, MODEL_MASK as u32).bits();
    let mut outcome = CellOutcome {
        interleavings: 0,
        torn: 0,
    };
    for order in interleave(&writer, &reader) {
        let mut word = initial;
        let mut loaded = initial;
        for op in order {
            match op {
                CellOp::Store => word = published,
                CellOp::Load => loaded = word,
            }
        }
        outcome.interleavings += 1;
        if loaded != initial && loaded != published {
            outcome.torn += 1;
        }
    }
    outcome
}
