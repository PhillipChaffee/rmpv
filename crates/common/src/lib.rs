//! Safe Rust port of mpv's `common/` folder.
//!
//! One module per C file, one function per C function, with mpv's names. The
//! conventions that relate each function to its C original are in the crate's
//! `README.md`.
//!
//! Charon reads the crate with `--cfg aeneas`. Under it the types derive no
//! traits, which the port itself does not need.

#![forbid(unsafe_code)]

#[expect(
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::manual_map,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod codecs;
pub mod host;
pub mod msg;
pub mod real;
