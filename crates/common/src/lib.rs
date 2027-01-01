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
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::question_mark,
    clippy::ref_option,
    clippy::single_match_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod av_common;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::question_mark,
    clippy::single_match_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod av_log;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_ilog2,
    clippy::manual_unwrap_or_default,
    clippy::many_single_char_names,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::suboptimal_flops,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod avutil;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::manual_is_multiple_of,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cdouble;
#[expect(
    clippy::cast_lossless,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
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
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::collapsible_if,
    clippy::implicit_clone,
    clippy::indexing_slicing,
    clippy::manual_assert_eq,
    clippy::manual_let_else,
    clippy::manual_unwrap_or_default,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::question_mark,
    clippy::ref_option,
    clippy::single_match_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod encode_lavc;
#[expect(
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod ffmpeg;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_range_contains,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod file_url;
pub mod global;
pub mod host;
pub mod m_option;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::byte_char_slices,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::collapsible_if,
    clippy::implicit_clone,
    clippy::indexing_slicing,
    clippy::manual_assert_eq,
    clippy::manual_let_else,
    clippy::manual_map,
    clippy::manual_range_contains,
    clippy::mem_replace_option_with_none,
    clippy::mem_replace_with_default,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::redundant_pattern_matching,
    clippy::ref_option,
    clippy::single_match_else,
    clippy::useless_let_if_seq,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod msg;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::comparison_chain,
    clippy::indexing_slicing,
    clippy::manual_assert_eq,
    clippy::mem_replace_with_default,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::question_mark,
    clippy::ref_option,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod playlist;
#[cfg(not(aeneas))]
pub mod real;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::mem_replace_with_default,
    clippy::option_if_let_else,
    clippy::ref_option,
    clippy::single_match_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod recorder;
#[expect(
    clippy::indexing_slicing,
    clippy::option_if_let_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stats;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod tags;
