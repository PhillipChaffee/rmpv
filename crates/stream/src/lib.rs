//! Safe Rust port of mpv's `stream/` folder.
//!
//! One module per C file, one function per C function, with mpv's names. The
//! conventions are those of `rmpv-misc`; the crate's `README.md` lists what
//! this crate adds to them.
//!
//! Charon reads the crate with `--cfg aeneas`. Under it the types derive no
//! traits, as in `rmpv-misc`.

#![forbid(unsafe_code)]

pub mod tags;

pub mod cookies;
pub mod network;
