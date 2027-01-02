//! Differential tests: each test runs a C function of mpv's `common/` and
//! its port on the same generated inputs and compares every result and
//! output.
//!
//! Each test prints `difftest <function>: <n> inputs agree`, with the name
//! of the C function, so the lines can be matched with mpv's source.

#![cfg_attr(
    not(mpv_build),
    expect(
        unused_crate_dependencies,
        reason = "without mpv's build the tests are not compiled, and they are what use the crates"
    )
)]
#![cfg(mpv_build)]

#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod av_common;
#[expect(
    clippy::expect_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod av_log;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod avutil;
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod cdouble;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod chmap;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
mod clib;
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod codecs;
#[expect(
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod common;
#[expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod encode_lavc;
#[expect(
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the numbers are small: levels, file descriptors, and the numbers of logs and buffers"
)]
mod msg;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the numbers of the objects are small, and the generated inputs wrap on purpose"
)]
mod playlist;
#[expect(
    clippy::indexing_slicing,
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the numbers are small"
)]
mod recorder;
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
mod stats;
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
mod tags;
