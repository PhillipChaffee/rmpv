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

pub mod cancel;
pub mod client;
pub mod global;
pub mod m_option;
pub mod msg;

pub mod backend;
pub mod cookies;
pub mod network;
pub mod stream;
pub mod stream_bstr;
pub mod stream_cb;
pub mod stream_concat;
pub mod stream_h;
pub mod stream_memory;
pub mod stream_null;
pub mod stream_slice;
pub mod tags;
