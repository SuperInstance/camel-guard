# RESULTS — camel-guard 0.1.1

Date: 2027-01-01. Scope: packaging and metadata only. Library, tests, and
README are byte-identical to published 0.1.0. PRE-REGISTRATION sha256
`214cdcbf5e7caaaa538bd976e55e06f99202ce807189580b8ad873421f67a5f6`.
No new kills. Nothing published in that packaging session. Subsequently published on crates.io (max 0.1.1 at this prose correction).

## What changed

- Added `LICENSE-MIT` and `LICENSE-APACHE`.
- Added `homepage = "https://crates.io/crates/camel-guard"`.
- Added `documentation = "https://docs.rs/camel-guard"`.
- Version 0.1.0 -> 0.1.1.
- `rust-version` stays 1.70. Dev-dependency stays `camel-cam-core = "0.1.2"`.
  Lock pins stay camel-cam-core 0.1.2 and camel-exact 0.1.2.

## Published baseline [measured]

Standalone published 0.1.0, `cargo test --locked` on stable 1.99.1:
11/13 passed, 2/13 failed. The two failures are the fixture assertions
`fixtures_total > 0` and `no fixtures were found`. The published test path
is `CARGO_MANIFEST_DIR/../../fixtures/valid`, which does not exist beside a
standalone tarball. The fixture path was not rewritten.

Scratch copy of the camel workspace, fixtures 100/100 `.pair` files,
published camel-guard member: 13/13 on stable and 13/13 on rustc 1.70.0.
Workspace lock is version 4. cargo 1.70.0 cannot read lockfile version 4,
so the lock was moved aside, the MSRV leg was run, and the lock was restored
byte-identical (sha256
`0b556685e3c3e01c1cb4f10f33c9237953cc93a98b5d43a9e3986a1eb3486c18`).

Published standalone fmt and clippy 1.101 were already clean. No fmt or
clippy repair was required.

Unlocked MSRV resolve of `camel-cam-core = "0.1.2"` selected camel-cam-core
0.1.4. Scratch pin `=0.1.2` reproduced the same standalone fixture outcome
on the published graph: 11/13, same two fixture failures.

## Candidate gates [measured]

| gate | result |
|---|---|
| standalone `cargo test --locked` stable | 11/13; same 2/13 fixture failures as published 0.1.0 |
| scratch camel workspace `cargo test --locked -p camel-guard` stable | 13/13 |
| scratch camel workspace MSRV 1.70, lock moved aside then restored | 13/13 |
| standalone MSRV 1.70, lock moved aside then restored | 11/13; unlocked resolve selected camel-cam-core 0.1.4 |
| scratch pin `=0.1.2` MSRV 1.70 | 11/13; same fixture failures; graph camel-cam-core 0.1.2 / camel-exact 0.1.2 |
| `cargo +1.101.0 clippy --all-targets -- -D warnings` | clean |
| `cargo fmt --check` | clean |

Workspace suite split: evidence 2/2, interleavings 5/5, stress 2/2,
trigger_table 4/4. Existing discriminators held on the workspace run:
fixture conversion found fixtures and lost 0 triggers.

## Disclosures

- `src/lib.rs` keeps `#![forbid(unsafe_code)]`.
- README has no rust doctest fence, and `lib.rs` does not include the README.
  That gap stays [design].
- Local camel workspace member depends on path crates; workspace camel-exact
  compiled as 0.1.1. The published standalone lock pins camel-exact 0.1.2.
- crates.io reverse dependencies of camel-guard: 0/0 at the freeze fetch.

## Self-containment fix (0.1.1, root packaging repair)

The published 0.1.0 tests/common/trigger.rs read ../../fixtures/valid —
outside the package, so the published crate failed 2/13 tests standalone
(pre-existing; the workspace context masked it). 0.1.1 ships the 100
valid .pair fixtures (564K) at tests/fixtures/valid and points the test
there. Test-only change; src/ byte-identical to 0.1.0. Standalone suite
now 13/13.
