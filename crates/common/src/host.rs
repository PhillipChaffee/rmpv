//! What `common/` calls outside itself: mpv's logger and the calls into
//! libavutil that reach the C library.
//!
//! Each is a method of [`Host`], named after the C function it stands for.
//! A function of the port that reaches one takes the host as its first
//! parameter, `h: &mut H`, before the parameters of the C function. Aeneas
//! translates the trait to a structure with one field per method and such a
//! function to one that takes an instance of it, so the translation names
//! no code outside the port and has no axiom for it.
//! [`crate::real::RealHost`] is the implementation the program runs.

use rmpv_misc::cprintf::CArg;

use crate::msg::MpLog;

/// The world outside the ported files. Every method may change it.
pub trait Host {
    /// `mp_msg(log, lev, format, ...)` of `common/msg.c`, with the variadic
    /// arguments in `args`.
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]);
    /// `av_strerror(errnum, errbuf, errbuf_size)` of libavutil, which asks
    /// the C library for the text of an `errno`. `errbuf` has room for
    /// `errbuf_size` bytes.
    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32;
}
