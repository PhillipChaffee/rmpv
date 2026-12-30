//! Safe Rust port of mpv's `misc/` folder.
//!
//! One module per C file, one function per C function, with mpv's names. The
//! conventions that relate each function to its C original are in the crate's
//! `README.md`.
//!
//! Charon reads the crate with `--cfg aeneas`. Under it the types derive no
//! traits: Aeneas rejects a derived implementation on a recursive type, and
//! the port itself uses none of them. For `pilot/misc-lean` alone it also
//! sets `--cfg aeneas_misc`, under which Charon's `rename` attribute gives
//! `cprintf::CArg` another name in Lean (see there).

#![forbid(unsafe_code)]
#![cfg_attr(aeneas_misc, feature(register_tool))]
#![cfg_attr(aeneas_misc, register_tool(charon))]

#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod clib;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_div_ceil,
    clippy::manual_ilog2,
    clippy::manual_is_power_of_two,
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod common;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::comparison_chain,
    clippy::indexing_slicing,
    clippy::many_single_char_names,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cprintf;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cscanf;
#[expect(
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod ctype;

#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod bstr;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::comparison_chain,
    clippy::indexing_slicing,
    clippy::manual_range_contains,
    clippy::many_single_char_names,
    clippy::missing_const_for_fn,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cfloat;
#[expect(
    clippy::indexing_slicing,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod charset_conv;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::nonminimal_bool,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod codepoint_width;
pub mod dispatch;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::manual_assert_eq,
    clippy::many_single_char_names,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod hash;
pub mod host;
#[expect(
    clippy::byte_char_slices,
    clippy::cast_lossless,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod io_utils;
#[expect(
    clippy::byte_char_slices,
    clippy::indexing_slicing,
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    clippy::similar_names,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod json;
#[expect(
    clippy::byte_char_slices,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::comparison_chain,
    clippy::indexing_slicing,
    clippy::manual_midpoint,
    clippy::missing_const_for_fn,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod language;
pub mod msg;
#[expect(
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod natural_sort;
#[expect(
    clippy::cast_lossless,
    clippy::indexing_slicing,
    clippy::manual_assert_eq,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod node;
#[expect(
    clippy::byte_char_slices,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::option_if_let_else,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod path_utils;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::indexing_slicing,
    clippy::manual_rotate,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod random;
pub mod real;
pub mod rendezvous;
pub mod thread_pool;
pub mod thread_tools;
pub mod threads;
