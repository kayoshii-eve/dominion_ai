// Runs the unit tests of `examples/capped.rs` under `cargo test`. The example is included as text
// (`include!`, which rustfmt does not follow), so that Cargo.toml needs no target for it: the mutation
// check copies Cargo.toml and `src/` only, and a target for a file outside `src/` would not build there.
#![allow(dead_code)]

include!("../examples/capped.rs");
