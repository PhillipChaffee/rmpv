//! Safe Rust port of mpv's `stream/` folder.
//!
//! One module per C file, one function per C function, with mpv's names.
//! `stream` holds the buffered reader; `backend` holds what a C stream keeps
//! as function pointers and `void *priv`. The conventions that relate each
//! function to its C original are in the crate's `README.md`.
//!
//! Charon reads the crate with `--cfg aeneas`. Under it the types derive no
//! traits: Aeneas rejects a derived implementation on a recursive type, and
//! the port itself uses none of them.

#![forbid(unsafe_code)]

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_is_multiple_of,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod aes;
#[expect(
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod av_common;
pub mod avio;
#[expect(
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cancel;
#[expect(
    clippy::missing_const_for_fn,
    clippy::struct_excessive_bools,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod client;
#[expect(
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod global;
pub mod host;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod m_option;
pub mod msg;
pub mod real;

#[expect(
    clippy::indexing_slicing,
    clippy::match_like_matches_macro,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::ref_option,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod backend;
#[expect(
    clippy::cast_possible_wrap,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::single_match,
    clippy::single_match_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod cookies;
#[expect(
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::single_match,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod network;
#[expect(
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod printf;
#[expect(
    clippy::byte_char_slices,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_assert_eq,
    clippy::manual_let_else,
    clippy::manual_range_contains,
    clippy::match_like_matches_macro,
    clippy::mem_replace_with_default,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::single_match,
    clippy::trivially_copy_pass_by_ref,
    clippy::useless_let_if_seq,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::missing_const_for_fn,
    clippy::option_if_let_else,
    clippy::single_match,
    clippy::single_match_else,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_aes_ctr;
#[expect(
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_avdevice;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_bstr;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::manual_let_else,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_cb;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::mem_replace_with_default,
    clippy::missing_const_for_fn,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_concat;
#[expect(
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_edl;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_env;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::single_match,
    clippy::struct_excessive_bools,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_file;
#[expect(
    clippy::missing_const_for_fn,
    clippy::struct_excessive_bools,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_h;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::collapsible_match,
    clippy::indexing_slicing,
    clippy::manual_let_else,
    clippy::manual_unwrap_or_default,
    clippy::option_if_let_else,
    clippy::ref_option,
    clippy::single_match,
    clippy::single_match_else,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_lavf;
#[expect(
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::option_if_let_else,
    clippy::single_match_else,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_memory;
#[expect(
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_mf;
#[expect(
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_mpv;
#[expect(
    clippy::missing_const_for_fn,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_null;
#[expect(
    clippy::bool_to_int_with_if,
    clippy::cast_lossless,
    clippy::cast_possible_truncation,
    clippy::manual_let_else,
    clippy::option_if_let_else,
    clippy::single_match,
    clippy::useless_let_if_seq,
    clippy::vec_init_then_push,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod stream_slice;
#[expect(
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    reason = "README.md, \"Lints\", gives the reason for each"
)]
pub mod tags;
