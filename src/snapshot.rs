//! Seqlock snapshot of a wider guard state.
//!
//! Some guard state does not fit in one 64-bit word: the epoch is 32 bits, the
//! ready mask 64 bits and the receipt tag 64 bits. Publishing those in three
//! separate atomics lets a reader mix two publishes. This module publishes
//! them under a sequence counter and validates the result with the receipt
//! tag, so a reader either observes one fully published snapshot or gets
//! `None`.
//!
//! # Single-writer assumption
//!
//! [`SeqGuard`] has exactly one writer (the planner) and any number of
//! readers. The sequence counter is incremented by that writer only.
//!
//! # Memory ordering
//!
//! The writer marks the counter odd, writes the fields with relaxed stores,
//! issues a release fence and then stores the even counter value with release
//! ordering. The counter is marked odd with a load and a store rather than a
//! read-modify-write, because the counter has a single writer and not every
//! target offers atomic compare-and-swap. The reader loads the counter with acquire ordering, reads the
//! fields with relaxed loads, issues an acquire fence and loads the counter
//! again; the snapshot is accepted only if both counter reads are equal and
//! even and the receipt tag matches the epoch and ready mask.

use crate::word::AtomicWord;
use core::sync::atomic::{fence, AtomicU32, Ordering};

/// FNV-1a 64-bit offset basis.
const FNV1A64_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;

/// FNV-1a 64-bit prime.
const FNV1A64_PRIME: u64 = 0x0000_0100_0000_01b3;

/// The 64-bit consistency tag of a snapshot.
///
/// It is the FNV-1a 64-bit hash of the 12 little-endian bytes of
/// `epoch` (u32) followed by `ready_mask` (u64).
pub const fn tag64(epoch: u32, ready_mask: u64) -> u64 {
    let epoch_bytes = epoch.to_le_bytes();
    let mask_bytes = ready_mask.to_le_bytes();
    let bytes = [
        epoch_bytes[0],
        epoch_bytes[1],
        epoch_bytes[2],
        epoch_bytes[3],
        mask_bytes[0],
        mask_bytes[1],
        mask_bytes[2],
        mask_bytes[3],
        mask_bytes[4],
        mask_bytes[5],
        mask_bytes[6],
        mask_bytes[7],
    ];
    let mut hash = FNV1A64_OFFSET;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u64;
        hash = hash.wrapping_mul(FNV1A64_PRIME);
        index += 1;
    }
    hash
}

/// A consistent guard snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The epoch of the snapshot.
    pub epoch: u32,
    /// The ready mask of the snapshot.
    pub ready_mask: u64,
    /// The receipt tag, computed over epoch and ready mask.
    pub receipt_tag: u64,
}

impl Snapshot {
    /// Builds a snapshot with the computed receipt tag.
    pub const fn new(epoch: u32, ready_mask: u64) -> Self {
        Self {
            epoch,
            ready_mask,
            receipt_tag: tag64(epoch, ready_mask),
        }
    }
}

/// A seqlock over a wider guard state. Single writer, lock-free readers.
///
/// A reader retries at most 64 times and then gives up, returning `None`;
/// it never returns a torn snapshot.
#[derive(Debug)]
pub struct SeqGuard {
    seq: AtomicU32,
    epoch: AtomicU32,
    ready_mask: AtomicWord,
    receipt_tag: AtomicWord,
}

impl SeqGuard {
    /// Maximum number of read attempts before `None` is returned.
    pub const MAX_ATTEMPTS: u32 = 64;

    /// Creates an empty guard: epoch 0, empty ready mask, matching tag.
    pub const fn new() -> Self {
        Self {
            seq: AtomicU32::new(0),
            epoch: AtomicU32::new(0),
            ready_mask: AtomicWord::new(0),
            receipt_tag: AtomicWord::new(tag64(0, 0)),
        }
    }

    /// Publishes a snapshot.
    ///
    /// The caller must be the single writer of this guard.
    pub fn publish(&self, snapshot: &Snapshot) {
        // A load and a store instead of a read-modify-write: the counter has
        // a single writer, so the two are equivalent, and not every target
        // has atomic compare-and-swap (ARMv6-M does not).
        let previous = self.seq.load(Ordering::Relaxed);
        self.seq.store(previous.wrapping_add(1), Ordering::Release);
        fence(Ordering::Release);
        self.epoch.store(snapshot.epoch, Ordering::Relaxed);
        self.ready_mask
            .store(snapshot.ready_mask, Ordering::Relaxed);
        self.receipt_tag
            .store(snapshot.receipt_tag, Ordering::Relaxed);
        fence(Ordering::Release);
        self.seq.store(previous.wrapping_add(2), Ordering::Release);
    }

    /// Reads a consistent snapshot, or `None` if the attempts are exhausted.
    pub fn read(&self) -> Option<Snapshot> {
        for _ in 0..Self::MAX_ATTEMPTS {
            let first = self.seq.load(Ordering::Acquire);
            if first & 1 != 0 {
                continue;
            }
            let epoch = self.epoch.load(Ordering::Relaxed);
            let ready_mask = self.ready_mask.load(Ordering::Relaxed);
            let receipt_tag = self.receipt_tag.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            let second = self.seq.load(Ordering::Acquire);
            if first == second && second & 1 == 0 && tag64(epoch, ready_mask) == receipt_tag {
                return Some(Snapshot {
                    epoch,
                    ready_mask,
                    receipt_tag,
                });
            }
        }
        None
    }
}

impl Default for SeqGuard {
    fn default() -> Self {
        Self::new()
    }
}
