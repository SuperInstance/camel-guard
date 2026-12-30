//! Single-word guard state.
//!
//! The guard state that a controller boundary must observe is the triple
//! (epoch, ready mask, receipt tag). Reading that triple from two separate
//! atomics tears: the reader can see a new mask with an old tag. This module
//! packs the triple into one 64-bit word whose receipt tag is computed from
//! the payload, so a single load either yields a fully consistent word or is
//! rejected.
//!
//! Word layout (`camel/guard@0`):
//!
//! | bits    | field        | type |
//! |---------|--------------|------|
//! | 48..=63 | `epoch`       | u16  |
//! | 16..=47 | `ready_mask`  | u32  |
//! | 0..=15  | `receipt_tag` | u16  |
//!
//! The receipt tag is not a free field: it is [`tag16`] of the epoch and the
//! ready mask, so it cannot be stale relative to the rest of the word.

use crate::word::AtomicWord;
use core::sync::atomic::Ordering;

/// FNV-1a 32-bit offset basis.
const FNV1A32_OFFSET: u32 = 0x811c_9dc5;

/// FNV-1a 32-bit prime.
const FNV1A32_PRIME: u32 = 0x0100_0193;

/// The 16-bit consistency tag of a guard word.
///
/// It is the low 16 bits of the FNV-1a 32-bit hash of
/// `epoch.to_le_bytes() || ready_mask.to_le_bytes()`.
pub const fn tag16(epoch: u16, ready_mask: u32) -> u16 {
    let epoch_bytes = epoch.to_le_bytes();
    let mask_bytes = ready_mask.to_le_bytes();
    let bytes = [
        epoch_bytes[0],
        epoch_bytes[1],
        mask_bytes[0],
        mask_bytes[1],
        mask_bytes[2],
        mask_bytes[3],
    ];
    let mut hash = FNV1A32_OFFSET;
    let mut index = 0;
    while index < bytes.len() {
        hash ^= bytes[index] as u32;
        hash = hash.wrapping_mul(FNV1A32_PRIME);
        index += 1;
    }
    (hash & 0xffff) as u16
}

/// A packed 64-bit guard word: epoch, ready mask and computed receipt tag.
///
/// The word is a plain value; the atomicity guarantee comes from the cell that
/// stores it, not from the value itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuardWord(u64);

impl GuardWord {
    /// Packs `epoch` and `ready_mask` and computes the receipt tag.
    pub const fn encode(epoch: u16, ready_mask: u32) -> Self {
        let tag = tag16(epoch, ready_mask);
        Self(((epoch as u64) << 48) | ((ready_mask as u64) << 16) | (tag as u64))
    }

    /// Reinterprets raw bits as a guard word.
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// The epoch field.
    pub const fn epoch(self) -> u16 {
        (self.0 >> 48) as u16
    }

    /// The ready-mask field.
    pub const fn ready_mask(self) -> u32 {
        ((self.0 >> 16) & 0xffff_ffff) as u32
    }

    /// The receipt-tag field.
    pub const fn tag(self) -> u16 {
        (self.0 & 0xffff) as u16
    }

    /// Whether the receipt tag matches the epoch and ready mask.
    pub const fn is_consistent(self) -> bool {
        self.tag() == tag16(self.epoch(), self.ready_mask())
    }

    /// The raw 64-bit representation.
    pub const fn bits(self) -> u64 {
        self.0
    }
}

/// A cell holding one guard word in one atomic.
///
/// A writer publishes with a single release store; a reader loads with a
/// single acquire load and either gets a consistent word or `None`.
#[derive(Debug)]
pub struct GuardCell {
    word: AtomicWord,
}

impl GuardCell {
    /// Creates a cell holding epoch 0 and an empty ready mask.
    pub const fn new() -> Self {
        Self {
            word: AtomicWord::new(GuardWord::encode(0, 0).bits()),
        }
    }

    /// Publishes a new guard state with a single release store.
    pub fn publish(&self, epoch: u16, ready_mask: u32) {
        self.word.store(
            GuardWord::encode(epoch, ready_mask).bits(),
            Ordering::Release,
        );
    }

    /// Reads the guard state with a single acquire load.
    ///
    /// Returns `None` when the loaded word is not self-consistent. On a
    /// target with native 64-bit atomics this never happens: the load returns
    /// either the previous or the next published word, and both are
    /// self-consistent.
    pub fn read(&self) -> Option<(u16, u32)> {
        let word = GuardWord::from_bits(self.word.load(Ordering::Acquire));
        if word.is_consistent() {
            Some((word.epoch(), word.ready_mask()))
        } else {
            None
        }
    }
}

impl Default for GuardCell {
    fn default() -> Self {
        Self::new()
    }
}
