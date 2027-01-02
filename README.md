# camel-guard

`camel/guard@0`: the narrow survivor of Camel claim 5 (T-minus causal wavefronts
over a lockless SmartCRDT). This crate is **not** a CRDT and has no wavefront
semantics. It contains exactly two mechanisms:

* `guard`: the guard state (epoch, ready mask, receipt tag) packed into one
  64-bit word whose receipt tag is *computed* from the payload, so a reader can
  detect a torn word with a single load.
* `snapshot`: a seqlock over a wider guard state (32-bit epoch, 64-bit ready
  mask, 64-bit receipt tag), single writer, that never returns a torn snapshot.
* `trigger`: an explicit T-minus trigger table that retains **every**
  `(move, action, lead_ticks)` row instead of collapsing them into a minimum,
  with a deterministic schedule and a regenerable row list.

Guarantees: no `unsafe`, no floating point, zero runtime dependencies,
`#![no_std]`, single-writer seqlock, tear-free reads.

Not established: real-time controller behaviour, servo timing, robot I/O,
multi-writer convergence, wait-freedom of the seqlock.

Evidence: `camel/results/p5-guard.json`, `camel/results/p5-guard.md`,
`camel/RESULTS-P5.md`.

## License

MIT OR Apache-2.0 — see [`LICENSE-MIT`](LICENSE-MIT) and [`LICENSE-APACHE`](LICENSE-APACHE).
