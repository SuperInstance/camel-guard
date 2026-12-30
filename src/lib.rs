#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(missing_docs)]

//! `camel/guard@0`: tear-free guard state and an explicit T-minus trigger table.
//!
//! This crate is the narrow survivor of Camel claim 5 (T-minus causal wavefronts
//! over a lockless SmartCRDT). It is **not** a CRDT: there is no join, no
//! convergence and no causal wavefront here. It provides exactly three things:
//!
//! * [`guard::GuardWord`] / [`guard::GuardCell`]: the guard state
//!   (epoch, ready mask, receipt tag) packed into one 64-bit word whose
//!   receipt tag is *computed* from the payload, so a reader can detect a torn
//!   word with a single load.
//! * [`snapshot::SeqGuard`]: a seqlock over a wider guard state (32-bit
//!   epoch, 64-bit ready mask, 64-bit receipt tag). Single writer; a reader
//!   either sees one fully published snapshot or gets `None`.
//! * [`trigger::TriggerTable`]: an explicit T-minus trigger table that keeps
//!   **every** `(move, action, lead_ticks)` row instead of collapsing them
//!   into a minimum tick.
//!
//! # Scope and non-claims
//!
//! Established by this crate (measurements in `camel/results/p5-guard.json`):
//!
//! * the guard snapshot is tear-free under every enumerated interleaving and
//!   under a host stress test;
//! * every trigger row handed to the table is retained and scheduled; the
//!   min-tick collapse of the rejected design does not occur here.
//!
//! **Not** established here: real-time controller behaviour, servo timing,
//! robot I/O, multi-writer convergence, wait-freedom of the seqlock, and any
//! claim of a "causal wavefront".
//!
//! # Memory model assumptions
//!
//! * [`snapshot::SeqGuard`] has a **single writer** (the planner) and any
//!   number of lock-free readers.
//! * [`guard::GuardCell`] has a single writer as well.
//! * The fields of a snapshot are published with relaxed stores and ordered by
//!   the surrounding sequence counter (release store / acquire loads), never by
//!   the fields themselves.
//!
//! # Portability note
//!
//! The crate is `no_std` and uses only `core` and `alloc`. On a target
//! with native 64-bit atomics the guard word is a single
//! `core::sync::atomic::AtomicU64`. On a target without them (for example
//! `thumbv8m`, whose baseline ARMv8-M has no 64-bit atomic instructions) the
//! 64-bit word is emulated with two 32-bit halves behind an internal sequence
//! counter, so a reader still never observes a torn word; see the
//! `word` module. The public API is identical on both.
//!
//! # No floating point
//!
//! No floating-point type appears anywhere in this crate: the crate denies
//! `clippy::float_arithmetic` and contains no floating-point literal, no
//! floating-point cast and no floating-point type name.
//!
//! # Deviations from the P5 prompt (both deliberate, both recorded in
//! `camel/RESULTS-P5.md`)
//!
//! 1. **The guard word is not literally an `AtomicU64` everywhere.** The
//!    prompt names `AtomicU64`; this box installs
//!    `thumbv8m.main-none-eabihf`, whose baseline ARMv8-M has no 64-bit
//!    atomic instructions (`target_has_atomic` is `"8"`, `"16"`, `"32"`,
//!    `"ptr"` but not `"64"`). A literal `AtomicU64` therefore does not
//!    compile for the very target the acceptance criteria name. The crate
//!    uses `crate::word::AtomicWord`, which is `AtomicU64` where the target
//!    has 64-bit atomics and an emulated two-half word with an internal
//!    sequence counter where it does not. The public API, the packing and the
//!    tear-freedom property are identical on both; on the emulated path a
//!    publish is no longer a single machine instruction.
//! 2. **The action-name helper is `alloc`-based and always compiled, not
//!    `std`-gated.** The prompt allows either a `std`-gated helper or one
//!    behind a non-default feature switched on by a dev-dependency. A
//!    dev-dependency on the crate itself is cyclic and makes the package
//!    unpublishable (`cargo publish` rejects it), so the helper lives in
//!    `adapter` on `alloc`. It is host-oriented in *use*, but every build of
//!    this crate stays `no_std`.

extern crate alloc;

pub mod guard;
pub mod snapshot;
pub mod trigger;

/// Host-side helper: stable action-name to action-id assignment.
///
/// The mapping is by **sorted name order**, so ids are deterministic and
/// independent of the order in which the names are first seen. Ids are
/// assigned from 0 upwards and `255` is reserved as the "unknown name"
/// sentinel, so at most 255 distinct names are supported.
///
/// The helper is host-oriented in *use* (it converts action names coming from
/// `camel/cam-pair@0` trigger rows), but it is implemented on `alloc`, not
/// on `std`: a `std`-gated variant would need a self dev-dependency to
/// switch the feature on for the test build, and a package that depends on
/// itself cannot be published. `alloc` keeps the crate publishable and
/// keeps every build `no_std`.
pub mod adapter {
    use alloc::string::String;
    use alloc::vec::Vec;

    /// Sentinel returned by the lookup closure for a name that is not in the
    /// table.
    pub const UNKNOWN_ACTION_ID: u8 = 255;

    /// Maximum number of distinct action names that can be assigned an id.
    pub const MAX_ACTION_NAMES: usize = 255;

    /// Assigns ids to `names` in sorted-name order.
    ///
    /// Returns the table as `(id, name)` pairs in ascending id order and a
    /// closure that maps a name to its id, or [`UNKNOWN_ACTION_ID`] when the
    /// name is not in the table.
    ///
    /// # Panics
    ///
    /// Panics if more than [`MAX_ACTION_NAMES`] distinct names are supplied.
    pub fn action_id_table(names: &[&str]) -> (Vec<(u8, String)>, impl Fn(&str) -> u8) {
        let mut unique: Vec<&str> = names.to_vec();
        unique.sort_unstable();
        unique.dedup();
        assert!(
            unique.len() <= MAX_ACTION_NAMES,
            "too many distinct action names: {} > {MAX_ACTION_NAMES}",
            unique.len()
        );
        let table: Vec<(u8, String)> = unique
            .iter()
            .enumerate()
            .map(|(index, name)| (index as u8, String::from(*name)))
            .collect();
        let lookup: Vec<(String, u8)> =
            table.iter().map(|(id, name)| (name.clone(), *id)).collect();
        let find = move |name: &str| -> u8 {
            lookup
                .iter()
                .find(|(candidate, _)| candidate == name)
                .map(|(_, id)| *id)
                .unwrap_or(UNKNOWN_ACTION_ID)
        };
        (table, find)
    }
}

/// Portable 64-bit atomic word.
///
/// On targets with native 64-bit atomics this is exactly
/// `core::sync::atomic::AtomicU64`, so a publish is one release store and a
/// read is one acquire load. On targets without 64-bit atomics the word is
/// emulated with two 32-bit halves guarded by an internal sequence counter:
/// a reader still never observes a torn word, but the word is no longer a
/// single machine word and a publish is no longer a single instruction.
pub(crate) mod word {
    /// Native 64-bit atomic word where the target provides one.
    #[cfg(target_has_atomic = "64")]
    pub(crate) type AtomicWord = core::sync::atomic::AtomicU64;

    /// Emulated 64-bit atomic word for targets without 64-bit atomics.
    #[cfg(not(target_has_atomic = "64"))]
    pub(crate) use emulated::AtomicWord;

    /// The emulated word, only compiled for targets without 64-bit atomics.
    #[cfg(not(target_has_atomic = "64"))]
    mod emulated {
        use core::sync::atomic::{AtomicU32, Ordering};

        /// A 64-bit word split into two 32-bit halves behind a counter.
        ///
        /// A store marks the counter odd, writes both halves and marks it
        /// even again; a load that sees an odd counter or a counter that
        /// changed retries. The word is therefore never observed torn, at the
        /// cost of no longer being a single machine word.
        #[derive(Debug)]
        pub(crate) struct AtomicWord {
            seq: AtomicU32,
            hi: AtomicU32,
            lo: AtomicU32,
        }

        impl AtomicWord {
            /// Creates a word holding `value`.
            pub(crate) const fn new(value: u64) -> Self {
                Self {
                    seq: AtomicU32::new(0),
                    hi: AtomicU32::new((value >> 32) as u32),
                    lo: AtomicU32::new(value as u32),
                }
            }

            /// Stores `value`, ordered by `order`.
            pub(crate) fn store(&self, value: u64, order: Ordering) {
                let previous = self.seq.load(Ordering::Relaxed);
                self.seq.store(previous.wrapping_add(1), Ordering::Relaxed);
                core::sync::atomic::fence(Ordering::Release);
                self.hi.store((value >> 32) as u32, Ordering::Relaxed);
                self.lo.store(value as u32, Ordering::Relaxed);
                core::sync::atomic::fence(Ordering::Release);
                self.seq.store(previous.wrapping_add(2), order);
            }

            /// Loads the word, ordered by `order`, retrying until stable.
            pub(crate) fn load(&self, order: Ordering) -> u64 {
                loop {
                    let first = self.seq.load(Ordering::Acquire);
                    if first & 1 != 0 {
                        core::hint::spin_loop();
                        continue;
                    }
                    let hi = self.hi.load(Ordering::Relaxed);
                    let lo = self.lo.load(Ordering::Relaxed);
                    core::sync::atomic::fence(Ordering::Acquire);
                    let second = self.seq.load(order);
                    if first == second {
                        return ((hi as u64) << 32) | (lo as u64);
                    }
                }
            }
        }
    }
}
