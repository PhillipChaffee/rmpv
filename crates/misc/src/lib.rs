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

pub mod clib;
pub mod common;
pub mod cprintf;
pub mod cscanf;
pub mod ctype;

pub mod bstr;
pub mod cfloat;
pub mod charset_conv;
pub mod codepoint_width;
pub mod dispatch;
pub mod hash;
pub mod host;
pub mod io_utils;
pub mod json;
pub mod language;
pub mod msg;
pub mod natural_sort;
pub mod node;
pub mod path_utils;
pub mod random;
pub mod real;
pub mod rendezvous;
pub mod thread_pool;
pub mod thread_tools;
pub mod threads;
