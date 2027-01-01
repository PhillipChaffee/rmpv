//! Safe Rust port of mpv's `common/` folder.
//!
//! One module per C file, one function per C function, with mpv's names. The
//! conventions that relate each function to its C original are in the crate's
//! `README.md`.
//!
//! Charon reads the crate with `--cfg aeneas`. Under it the types derive no
//! traits, which the port itself does not need.

#![forbid(unsafe_code)]

pub mod av_common;
pub mod av_log;
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_ilog2,
    clippy::many_single_char_names,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::suboptimal_flops,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod avutil;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::manual_is_multiple_of,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cdouble;
pub mod chmap;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod clib;
#[expect(
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::manual_map,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod codecs;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::redundant_guards,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod common;
pub mod demux;
pub mod ffmpeg;
pub mod global;
pub mod host;
pub mod msg;
#[cfg(not(aeneas))]
pub mod real;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod tags;
