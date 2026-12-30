//! Exhaustive interleaving model of the guard components.
//!
//! The models enumerate every linear extension of the writer and reader
//! operation chains, so the results are exhaustive, not sampled.

mod common;

use common::model;

#[test]
fn two_word_model_detects_the_documented_tear() {
    let outcome = model::two_word_model();
    assert_eq!(outcome.interleavings, 6, "six interleavings expected");
    assert_eq!(
        outcome.torn, 2,
        "the model must reproduce the documented tear"
    );
    assert_eq!(outcome.consistent_new, 2);
    assert_eq!(outcome.consistent_old, 2);
}

#[test]
fn seq_guard_never_accepts_a_torn_snapshot() {
    let outcome = model::seq_guard_model();
    assert_eq!(outcome.interleavings, 252, "252 interleavings expected");
    assert_eq!(
        outcome.accepted_torn, 0,
        "the seqlock accepted a torn snapshot"
    );
    assert!(outcome.accepted > 0, "the model must accept something");
    assert_eq!(outcome.accepted, outcome.distinct_accepted);
}

#[test]
fn guard_cell_never_tears() {
    let outcome = model::guard_cell_model();
    assert_eq!(outcome.interleavings, 2, "two interleavings expected");
    assert_eq!(outcome.torn, 0, "the single-word cell tore");
}

#[test]
fn retry_model_reproduces_the_single_attempt_model() {
    let single = model::seq_guard_model();
    let retry = model::seq_guard_retry_model(1);
    // The retry model stops the reader the moment it decides, so it walks
    // fewer distinct paths than the 252 fixed-chain interleavings; the set of
    // accepted snapshots is the same.
    assert_eq!(retry.accepted, single.accepted);
    assert_eq!(retry.accepted_torn, 0);
    assert!(
        retry.gave_up > 0,
        "the single-attempt model must reject something"
    );
    assert!(retry.leaves < single.interleavings);
}

#[test]
fn retry_model_never_accepts_a_torn_snapshot() {
    let retry = model::seq_guard_retry_model(4);
    assert!(
        retry.leaves > 252,
        "the retry model must explore more than one attempt"
    );
    assert!(retry.accepted > 0, "the retry model must accept something");
    assert_eq!(
        retry.accepted_torn, 0,
        "the retrying seqlock accepted a torn snapshot"
    );
}
