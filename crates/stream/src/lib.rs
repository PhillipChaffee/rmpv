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

pub mod aes;
pub mod av_common;
pub mod avio;
pub mod avlib;
pub mod cancel;
pub mod client;
pub mod global;
pub mod handle;
pub mod host;
pub mod m_option;
pub mod msg;
pub mod real;

pub mod backend;
pub mod cookies;
pub mod network;
pub mod printf;
pub mod stream;
pub mod stream_aes_ctr;
pub mod stream_avdevice;
pub mod stream_bstr;
pub mod stream_cb;
pub mod stream_concat;
pub mod stream_edl;
pub mod stream_env;
pub mod stream_file;
pub mod stream_h;
pub mod stream_lavf;
pub mod stream_memory;
pub mod stream_mf;
pub mod stream_mpv;
pub mod stream_null;
pub mod stream_slice;
pub mod tags;
