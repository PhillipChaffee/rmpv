//! `vsnprintf` as glibc 2.39 behaves in the "C" locale, for the
//! `bstr_xappend_asprintf` family.
//!
//! A C variadic call becomes a slice of [`CArg`]: each argument as the C
//! callee sees it after the default argument promotions. The format string is
//! interpreted the way glibc's `__printf_buffer` does it
//! (`stdio-common/vfprintf-internal.c` and `vfprintf-process-arg.c` for
//! integers, strings and pointers, `printf_fp.c` for `%f`, `%e` and `%g`,
//! `printf_fphex.c` for `%a`).
//!
//! What the port does not model is refused with [`PrintfError::Unsupported`]
//! instead of being approximated: positional arguments (`%1$d`), `%n`, `%m`,
//! wide characters and strings (`%lc`, `%ls`, `%C`, `%S`), `long double`
//! (`%Lf`), the `I` flag, the `wN` length modifiers, and every conversion
//! glibc does not know (which glibc prints back literally). An argument of
//! the wrong kind, or a missing one, is undefined behaviour in C and is
//! refused with [`PrintfError::BadArgument`].
//!
//! Floats are formatted from their bits with integer arithmetic only
//! ([`crate::cfloat`]), so Aeneas translates the whole module.

use crate::cfloat::{abs_u64, fixed_text, sig_digits};
use crate::clib::cstr_at as at;
use crate::ctype::mp_isdigit as is_digit;

/// `EINVAL`: glibc's error for a format that ends inside a conversion.
pub const EINVAL: i32 = 22;
/// `EOVERFLOW`: glibc's error for a width, precision or output length above
/// `INT_MAX`.
pub const EOVERFLOW: i32 = 75;

const INT_MAX: u64 = i32::MAX as u64;

/// One argument of a C variadic call, after the default argument promotions.
/// The sizes are those of x86-64 Linux (LP64).
#[derive(Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
// The translation of `rmpv-stream` holds this type too, and Aeneas names
// the instance that reads an enum's discriminant after the type's last
// name alone, so two `CArg` in one Lean environment would clash.
#[cfg_attr(aeneas_misc, charon::rename("PrintfArg"))]
pub enum CArg<'a> {
    /// `int`, and `char`, `short` and `bool` promoted to it.
    Int(i32),
    /// `unsigned int`, and `unsigned char` and `unsigned short` promoted to
    /// `int`, whose bits `va_arg(ap, unsigned)` reads the same.
    UInt(u32),
    /// `long`, `long long`, `ssize_t`, `ptrdiff_t`, `intmax_t`, `int64_t`.
    Long(i64),
    /// `unsigned long`, `unsigned long long`, `size_t`, `uintmax_t`,
    /// `uint64_t`.
    ULong(u64),
    /// `double`, and `float` promoted to it, as its bit pattern.
    Double(u64),
    /// `const char *`: a C string (it ends at its first NUL or at the end
    /// of the slice), or `None` for NULL.
    Str(Option<&'a [u8]>),
    /// `void *` for `%p`, as its address.
    Ptr(usize),
}

// The `Clone` impls of this module are written out: Charon's translation of
// a derived `Clone` stops Aeneas with an internal error.
#[expect(clippy::expl_impl_clone_on_copy, reason = "see the note above")]
impl Clone for CArg<'_> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Why [`vsnprintf`] produced no output.
#[derive(Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub enum PrintfError {
    /// glibc fails too: `vsnprintf` returns -1 with this `errno`
    /// ([`EINVAL`] or [`EOVERFLOW`]).
    Failed(i32),
    /// The conversion at this byte offset of the format is outside what the
    /// port models (see the module documentation).
    Unsupported(usize),
    /// The argument with this index is missing, or is not of the kind its
    /// conversion reads. In C this is undefined behaviour.
    BadArgument(usize),
}

#[expect(clippy::expl_impl_clone_on_copy, reason = "see the note above")]
impl Clone for PrintfError {
    fn clone(&self) -> Self {
        *self
    }
}

/// The output being built. Padding is kept as a run, so that a width or
/// precision near `INT_MAX` costs nothing until the text is known to fit.
struct Out {
    /// The runs before `bytes`.
    runs: Vec<Run>,
    /// The bytes written since the last run of padding.
    bytes: Vec<u8>,
    count: u64,
}

enum Run {
    Bytes(Vec<u8>),
    Fill(u8, u64),
}

impl Out {
    fn put(&mut self, b: u8) {
        self.bytes.push(b);
        self.count += 1;
    }

    fn write(&mut self, s: &[u8]) {
        self.bytes.extend_from_slice(s);
        self.count += s.len() as u64;
    }

    /// `__printf_buffer_pad`: nothing for a count of 0 or less.
    #[expect(clippy::mem_replace_with_default, reason = "no mem::take in Aeneas")]
    fn pad(&mut self, b: u8, n: i64) {
        if n > 0 {
            let bytes = core::mem::replace(&mut self.bytes, Vec::new());
            self.runs.push(Run::Bytes(bytes));
            self.runs.push(Run::Fill(b, n as u64));
            self.count += n as u64;
        }
    }

    /// `__printf_buffer_done`: the text, or `EOVERFLOW` if it is longer
    /// than `INT_MAX`.
    fn done(self) -> Result<Vec<u8>, PrintfError> {
        if self.count > INT_MAX {
            return Err(PrintfError::Failed(EOVERFLOW));
        }
        let mut text = Vec::with_capacity(self.count as usize);
        let mut i = 0;
        while i < self.runs.len() {
            match &self.runs[i] {
                Run::Bytes(v) => text.extend_from_slice(v),
                Run::Fill(b, n) => text.resize(text.len() + *n as usize, *b),
            }
            i += 1;
        }
        text.extend_from_slice(&self.bytes);
        Ok(text)
    }
}

/// The flags, width and precision of one conversion (glibc's `printf_info`).
#[expect(
    clippy::struct_excessive_bools,
    reason = "glibc's printf_info flags, one for each flag character"
)]
#[derive(Copy)]
struct Spec {
    alt: bool,
    space: bool,
    left: bool,
    showsign: bool,
    pad: u8,
    /// An `int`: glibc adjusts it with `int` arithmetic, which wraps.
    width: i32,
    prec: i64,
    conv: u8,
}

/// The length modifiers, as glibc records them on LP64.
#[expect(
    clippy::struct_excessive_bools,
    reason = "glibc's own four flags; `hh` and `h` exclude each other, `L` implies `l`"
)]
#[derive(Copy)]
struct Length {
    is_char: bool,
    is_short: bool,
    is_long: bool,
    is_long_double: bool,
}

/// `width -= n` on glibc's `int` width: the difference is truncated to
/// `int`, as the compiled C does.
fn sub(width: i32, n: i64) -> i32 {
    (width as i64).wrapping_sub(n) as i32
}

#[expect(clippy::expl_impl_clone_on_copy, reason = "see the note above")]
impl Clone for Spec {
    fn clone(&self) -> Self {
        *self
    }
}

#[expect(clippy::expl_impl_clone_on_copy, reason = "see the note above")]
impl Clone for Length {
    fn clone(&self) -> Self {
        *self
    }
}

/// glibc's `read_int`: the decimal number at `f[*i]`, or `None` above
/// `INT_MAX`. Leaves `*i` after the digits.
fn read_int(f: &[u8], i: &mut usize) -> Option<i64> {
    let mut v: Option<i64> = Some(0);
    while is_digit(at(f, *i)) {
        let d = (at(f, *i) - b'0') as i64;
        v = match v {
            Some(n) if n * 10 + d <= INT_MAX as i64 => Some(n * 10 + d),
            _ => None,
        };
        *i += 1;
    }
    v
}

/// How many arguments the conversions so far have taken.
struct Args {
    next: usize,
}

impl Args {
    fn take<'a>(&mut self, list: &[CArg<'a>]) -> Result<(usize, CArg<'a>), PrintfError> {
        let i = self.next;
        self.next += 1;
        if i < list.len() {
            Ok((i, list[i]))
        } else {
            Err(PrintfError::BadArgument(i))
        }
    }

    fn int(&mut self, list: &[CArg<'_>]) -> Result<u32, PrintfError> {
        match self.take(list)? {
            (_, CArg::Int(v)) => Ok(v as u32),
            (_, CArg::UInt(v)) => Ok(v),
            (i, _) => Err(PrintfError::BadArgument(i)),
        }
    }

    /// `va_arg(ap, long)` or `va_arg(ap, unsigned long)`: the 64 bits.
    fn long(&mut self, list: &[CArg<'_>]) -> Result<u64, PrintfError> {
        match self.take(list)? {
            (_, CArg::Long(v)) => Ok(v as u64),
            (_, CArg::ULong(v)) => Ok(v),
            (i, _) => Err(PrintfError::BadArgument(i)),
        }
    }

    /// The argument of `%d` and `%i`, converted as glibc converts it.
    fn signed(&mut self, list: &[CArg<'_>], len: Length) -> Result<i64, PrintfError> {
        Ok(if len.is_long_double || len.is_long {
            self.long(list)? as i64
        } else if len.is_char {
            self.int(list)? as u8 as i8 as i64
        } else if len.is_short {
            self.int(list)? as u16 as i16 as i64
        } else {
            self.int(list)? as i32 as i64
        })
    }

    /// The argument of `%u`, `%o`, `%x`, `%X`, `%b` and `%B`.
    fn unsigned(&mut self, list: &[CArg<'_>], len: Length) -> Result<u64, PrintfError> {
        Ok(if len.is_long_double || len.is_long {
            self.long(list)?
        } else if len.is_char {
            self.int(list)? as u8 as u64
        } else if len.is_short {
            self.int(list)? as u16 as u64
        } else {
            self.int(list)? as u64
        })
    }

    fn double(&mut self, list: &[CArg<'_>]) -> Result<u64, PrintfError> {
        match self.take(list)? {
            (_, CArg::Double(v)) => Ok(v),
            (i, _) => Err(PrintfError::BadArgument(i)),
        }
    }

    fn string<'a>(&mut self, list: &[CArg<'a>]) -> Result<Option<&'a [u8]>, PrintfError> {
        match self.take(list)? {
            (_, CArg::Str(v)) => Ok(v),
            (i, _) => Err(PrintfError::BadArgument(i)),
        }
    }

    fn pointer(&mut self, list: &[CArg<'_>]) -> Result<usize, PrintfError> {
        match self.take(list)? {
            (_, CArg::Ptr(v)) => Ok(v),
            (i, _) => Err(PrintfError::BadArgument(i)),
        }
    }
}

/// What `vsnprintf(NULL, 0, fmt, args)` computes, with the text it would
/// have written. `fmt` is a C string.
///
/// # Errors
///
/// [`PrintfError::Failed`] where glibc returns -1, and the port's two
/// refusals; see [`PrintfError`].
pub fn vsnprintf(fmt: &[u8], args: &[CArg<'_>]) -> Result<Vec<u8>, PrintfError> {
    let mut out = Out {
        runs: Vec::new(),
        bytes: Vec::new(),
        count: 0,
    };
    let list = args;
    let mut args = Args { next: 0 };
    format_from(fmt, 0, list, &mut args, &mut out)?;
    out.done()
}

/// Writes the format from `fmt[i]` on.
fn format_from(
    fmt: &[u8],
    i: usize,
    list: &[CArg<'_>],
    args: &mut Args,
    out: &mut Out,
) -> Result<(), PrintfError> {
    if at(fmt, i) == 0 {
        return Ok(());
    }
    let mut next = i;
    if let Some(e) = format_step(fmt, &mut next, list, args, out) {
        return Err(e);
    }
    format_from(fmt, next, list, args, out)
}

/// Writes the literal byte or the conversion at `fmt[*i]`, which is not
/// the end of the format, and moves `*i` past it. Returns why the output
/// failed, if it did.
#[expect(clippy::manual_ok_err, reason = "Aeneas has no model of Result::err")]
fn format_step(
    fmt: &[u8],
    i: &mut usize,
    list: &[CArg<'_>],
    args: &mut Args,
    out: &mut Out,
) -> Option<PrintfError> {
    let c = at(fmt, *i);
    let start = *i;
    *i += 1;
    if c != b'%' {
        out.put(c);
        return None;
    }
    match conversion(fmt, start, i, list, args, out) {
        Ok(()) => None,
        Err(e) => Some(e),
    }
}

/// Parses the flags, width and precision of the conversion that starts at
/// `fmt[start]` (`%`), taking `*` arguments. `*i` is just after the `%`, and
/// is left after the precision.
fn parse_spec(
    fmt: &[u8],
    start: usize,
    i: &mut usize,
    list: &[CArg<'_>],
    args: &mut Args,
) -> Result<Spec, PrintfError> {
    let mut s = Spec {
        alt: false,
        space: false,
        left: false,
        showsign: false,
        pad: b' ',
        width: 0,
        prec: -1,
        conv: 0,
    };
    parse_flags(fmt, start, i, &mut s)?;
    parse_width(fmt, start, i, list, args, &mut s)?;
    parse_precision(fmt, start, i, list, args, &mut s)?;
    Ok(s)
}

/// Step 0: the flags at `fmt[*i]`, in any order and number.
fn parse_flags(fmt: &[u8], start: usize, i: &mut usize, s: &mut Spec) -> Result<(), PrintfError> {
    loop {
        match at(fmt, *i) {
            b' ' => s.space = true,
            b'+' => s.showsign = true,
            b'-' => {
                s.left = true;
                s.pad = b' ';
            }
            b'#' => s.alt = true,
            b'0' if !s.left => s.pad = b'0',
            // Grouping: the "C" locale has no thousands separator.
            b'0' | b'\'' => {}
            b'I' => return Err(PrintfError::Unsupported(start)),
            _ => return Ok(()),
        }
        *i += 1;
    }
}

/// The refusal for digits after a `*` at `fmt[i]` (`%*N$`, or digits glibc
/// does not accept there): `EOVERFLOW` if they are above `INT_MAX`.
fn star_digits(fmt: &[u8], start: usize, i: usize) -> PrintfError {
    let mut j = i;
    if read_int(fmt, &mut j).is_none() {
        return PrintfError::Failed(EOVERFLOW);
    }
    PrintfError::Unsupported(start)
}

/// The width at `fmt[*i]`: digits, or `*` taking an `int` argument.
fn parse_width(
    fmt: &[u8],
    start: usize,
    i: &mut usize,
    list: &[CArg<'_>],
    args: &mut Args,
    s: &mut Spec,
) -> Result<(), PrintfError> {
    if at(fmt, *i) == b'*' {
        *i += 1;
        if is_digit(at(fmt, *i)) {
            return Err(star_digits(fmt, start, *i));
        }
        let w = args.int(list)? as i32;
        if w < 0 {
            // glibc negates an int: INT_MIN stays negative.
            s.width = 0_i32.wrapping_sub(w);
            s.pad = b' ';
            s.left = true;
        } else {
            s.width = w;
        }
    } else if is_digit(at(fmt, *i)) {
        let w = read_int(fmt, i).ok_or(PrintfError::Failed(EOVERFLOW))?;
        s.width = w as i32;
        if at(fmt, *i) == b'$' {
            return Err(PrintfError::Unsupported(start));
        }
    }
    Ok(())
}

/// The precision at `fmt[*i]`: `.` then digits, `*` taking an `int`
/// argument, or nothing (0).
fn parse_precision(
    fmt: &[u8],
    start: usize,
    i: &mut usize,
    list: &[CArg<'_>],
    args: &mut Args,
    s: &mut Spec,
) -> Result<(), PrintfError> {
    if at(fmt, *i) != b'.' {
        return Ok(());
    }
    *i += 1;
    if at(fmt, *i) == b'*' {
        *i += 1;
        if is_digit(at(fmt, *i)) {
            return Err(star_digits(fmt, start, *i));
        }
        let p = args.int(list)? as i32;
        s.prec = if p < 0 { -1 } else { p as i64 };
    } else if is_digit(at(fmt, *i)) {
        s.prec = read_int(fmt, i).ok_or(PrintfError::Failed(EOVERFLOW))?;
    } else {
        s.prec = 0;
    }
    Ok(())
}

/// One length modifier character `c` after the modifiers that led to
/// `step`: records it in `len` and returns the next step, or 0 if `c` ends
/// the modifiers.
fn length_step(len: &mut Length, step: u8, c: u8) -> u8 {
    match (step, c) {
        (2, b'h') => {
            len.is_short = true;
            3
        }
        (3, b'h') => {
            len.is_short = false;
            len.is_char = true;
            5
        }
        (2, b'l') => {
            len.is_long = true;
            4
        }
        (2, b'L' | b'q') | (4, b'l') => {
            len.is_long_double = true;
            len.is_long = true;
            5
        }
        // size_t, ptrdiff_t and intmax_t are as wide as long on LP64.
        (2, b'z' | b'Z' | b't' | b'j') => {
            len.is_long = true;
            5
        }
        _ => 0,
    }
}

/// Parses the length modifiers at `fmt[*i]`. Returns them and glibc's jump
/// table for what may follow: 2 after none, 3 after one `h`, 4 after one
/// `l`, 5 after a complete modifier.
fn parse_length(fmt: &[u8], start: usize, i: &mut usize) -> Result<(Length, u8), PrintfError> {
    let mut len = Length {
        is_char: false,
        is_short: false,
        is_long: false,
        is_long_double: false,
    };
    let mut step = 2;
    let mut more = true;
    while more {
        let c = at(fmt, *i);
        if step == 2 && c == b'w' {
            return Err(PrintfError::Unsupported(start));
        }
        let next = length_step(&mut len, step, c);
        if next == 0 {
            more = false;
        } else {
            step = next;
            *i += 1;
        }
    }
    Ok((len, step))
}

/// Parses and writes the conversion that starts at `fmt[start]` (`%`);
/// `*i` is just after the `%`, and is left after the conversion character.
fn conversion(
    fmt: &[u8],
    start: usize,
    i: &mut usize,
    list: &[CArg<'_>],
    args: &mut Args,
    out: &mut Out,
) -> Result<(), PrintfError> {
    let unsupported = Err(PrintfError::Unsupported(start));
    let mut s = parse_spec(fmt, start, i, list, args)?;
    let (len, step) = parse_length(fmt, start, i)?;
    let c = at(fmt, *i);
    s.conv = c;
    admit(c, step, start)?;
    *i += 1;
    match c {
        b'%' => out.put(b'%'),
        b'd' | b'i' => {
            let v = args.signed(list, len)?;
            integer(out, s, 10, v < 0, abs_u64(v));
        }
        b'u' | b'o' | b'x' | b'X' | b'b' | b'B' => {
            let v = args.unsigned(list, len)?;
            let base = base_of(c);
            // ISO C defines `+` and ` ` for signed conversions only.
            s.showsign = false;
            s.space = false;
            integer(out, s, base, false, v);
        }
        b'p' => pointer(out, s, args.pointer(list)?),
        b'c' => {
            if len.is_long {
                return unsupported;
            }
            character(out, s, args.int(list)? as u8);
        }
        b's' => {
            if len.is_long {
                return unsupported;
            }
            let v = args.string(list)?;
            string(out, s, v);
        }
        b'e' | b'E' | b'f' | b'F' | b'g' | b'G' => {
            if len.is_long_double {
                return unsupported;
            }
            let bits = args.double(list)?;
            float(out, s, bits);
        }
        b'a' | b'A' => {
            if len.is_long_double {
                return unsupported;
            }
            let bits = args.double(list)?;
            float_hex(out, s, bits);
        }
        // %n, %m, %C, %S
        _ => return unsupported,
    }
    Ok(())
}

/// The base of the unsigned conversion `c`.
fn base_of(c: u8) -> u64 {
    match c {
        b'u' => 10,
        b'o' => 8,
        b'x' | b'X' => 16,
        _ => 2,
    }
}

/// Whether glibc's jump table for `step` admits the conversion character
/// `c`; anything else is glibc's `form_unknown`.
fn admit(c: u8, step: u8, start: usize) -> Result<(), PrintfError> {
    let admitted = match c {
        b'%' | b'd' | b'i' | b'u' | b'o' | b'x' | b'X' | b'b' | b'B' | b'n' => true,
        b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' | b'c' | b's' | b'S' | b'p'
        | b'm' | b'C' => step != 3,
        _ => false,
    };
    if admitted {
        Ok(())
    } else if c == 0 {
        // The format ended inside the conversion.
        Err(PrintfError::Failed(EINVAL))
    } else {
        Err(PrintfError::Unsupported(start))
    }
}

/// `%p` of the address `p`.
fn pointer(out: &mut Out, mut s: Spec, p: usize) {
    if p == 0 {
        // "(nil)", printed whole whatever the precision.
        if s.prec < 5 {
            s.prec = 5;
        }
        string(out, s, Some(b"(nil)"));
    } else {
        // `%#lx`, keeping the `+` and ` ` flags.
        s.alt = true;
        s.conv = b'x';
        integer(out, s, 16, false, p as u64);
    }
}

/// `%c` of `ch`.
fn character(out: &mut Out, s: Spec, ch: u8) {
    let width = sub(s.width, 1);
    if !s.left {
        out.pad(b' ', width.into());
    }
    out.put(ch);
    if s.left {
        out.pad(b' ', width.into());
    }
}

/// The digits of `v` in `base`, most significant first (`_itoa_word`).
fn itoa(mut v: u64, base: u64, upper: bool) -> Vec<u8> {
    let digits: &[u8; 16] = if upper {
        b"0123456789ABCDEF"
    } else {
        b"0123456789abcdef"
    };
    let mut rev = Vec::new();
    loop {
        rev.push(digits[(v % base) as usize]);
        v /= base;
        if v == 0 {
            break;
        }
    }
    rev.reverse();
    rev
}

/// The sign character glibc writes before a number: `-`, then the `+`
/// and ` ` flags in that order of priority.
fn sign_char(s: Spec, is_negative: bool) -> Option<u8> {
    if is_negative {
        Some(b'-')
    } else if s.showsign {
        Some(b'+')
    } else if s.space {
        Some(b' ')
    } else {
        None
    }
}

/// An integer conversion's parts, in the order they are written.
struct Number {
    sign: Option<u8>,
    /// `0x`, `0X`, `0b` or `0B` (`#` flag, nonzero value).
    prefix: bool,
    /// The extra `0` of `%#o`.
    octal_marker: bool,
    /// Zeros the precision adds before the digits.
    prec_inc: i64,
    digits: Vec<u8>,
}

/// glibc's `LABEL (number)` and `LABEL (unsigned_number)`: an integer of
/// magnitude `word` and sign `is_negative`.
fn integer(out: &mut Out, mut s: Spec, base: u64, is_negative: bool, word: u64) {
    let mut prec = s.prec;
    if prec < 0 {
        prec = 1;
    } else {
        // A precision turns the `0` flag off.
        s.pad = b' ';
    }
    let digits = if prec == 0 && word == 0 {
        if base == 8 && s.alt {
            vec![b'0'; 1]
        } else {
            Vec::new()
        }
    } else {
        itoa(word, base, s.conv == b'X')
    };
    let number_length = digits.len() as i64;
    let n = Number {
        sign: sign_char(s, is_negative),
        prefix: word != 0 && s.alt && (base == 16 || base == 2),
        octal_marker: prec <= number_length && word != 0 && s.alt && base == 8,
        prec_inc: (prec - number_length).max(0),
        digits,
    };
    if s.left {
        integer_left(out, s, &n);
    } else {
        integer_right(out, s, &n);
    }
}

/// [`integer`] with the `-` flag: the number, then spaces.
fn integer_left(out: &mut Out, s: Spec, n: &Number) {
    let mut width = s.width;
    if let Some(b) = n.sign {
        out.put(b);
        width = sub(width, 1);
    }
    if n.prefix {
        out.put(b'0');
        out.put(s.conv);
        width = sub(width, 2);
    }
    if n.octal_marker {
        width = sub(width, 1);
    }
    width = sub(width, n.digits.len() as i64 + n.prec_inc);
    out.pad(b'0', n.prec_inc);
    if n.octal_marker {
        out.put(b'0');
    }
    out.write(&n.digits);
    out.pad(b' ', width.into());
}

/// [`integer`] right-aligned: spaces, or zeros after the sign and prefix.
fn integer_right(out: &mut Out, s: Spec, n: &Number) {
    let mut width = sub(s.width, n.digits.len() as i64 + n.prec_inc);
    if n.prefix {
        width = sub(width, 2);
    }
    if n.octal_marker {
        width = sub(width, 1);
    }
    if n.sign.is_some() {
        width = sub(width, 1);
    }
    if s.pad == b' ' {
        out.pad(b' ', width.into());
        width = 0;
    }
    if let Some(b) = n.sign {
        out.put(b);
    }
    if n.prefix {
        out.put(b'0');
        out.put(s.conv);
    }
    width = sub(width, -n.prec_inc);
    out.pad(b'0', width.into());
    if n.octal_marker {
        out.put(b'0');
    }
    out.write(&n.digits);
}

/// glibc's `LABEL (print_string)`.
fn string(out: &mut Out, s: Spec, v: Option<&[u8]>) {
    let mut text = Vec::new();
    match v {
        // "(null)" only if it fits the precision.
        None => {
            if s.prec == -1 || s.prec >= 6 {
                text.extend_from_slice(b"(null)");
            }
        }
        Some(v) => {
            let mut n = crate::clib::strlen(v);
            if s.prec >= 0 && (s.prec as usize) < n {
                n = s.prec as usize;
            }
            text.extend_from_slice(&v[..n]);
        }
    }
    let width = sub(s.width, text.len() as i64);
    if width < 0 {
        out.write(&text);
        return;
    }
    if !s.left {
        out.pad(b' ', width.into());
    }
    out.write(&text);
    if s.left {
        out.pad(b' ', width.into());
    }
}

const SIGN_BIT: u64 = 1 << 63;
const EXP_MASK: u64 = 0x7ff0_0000_0000_0000;
const MANT_MASK: u64 = (1 << 52) - 1;

/// A double's decimal digits beyond this many places after the point are
/// all 0 (2^-1074 has 1074 of them).
const MAX_FRAC_DIGITS: i64 = 1074;
/// ... and it has at most this many significant digits.
const MAX_SIG_DIGITS: i64 = 800;

/// The `inf` and `nan` of `printf_fp.c` and `printf_fphex.c`: padded with
/// spaces whatever the flags.
fn special(out: &mut Out, s: Spec, negative: bool, word: [u8; 3]) {
    let sign = sign_char(s, negative);
    let mut width = s.width;
    if sign.is_some() {
        width = sub(width, 1);
    }
    width = sub(width, 3);
    if !s.left {
        out.pad(b' ', width.into());
    }
    if let Some(b) = sign {
        out.put(b);
    }
    out.write(&word);
    if s.left {
        out.pad(b' ', width.into());
    }
}

fn special_word(s: Spec, bits: u64) -> Option<[u8; 3]> {
    let upper = s.conv >= b'A' && s.conv <= b'Z';
    let magnitude = bits & !SIGN_BIT;
    if magnitude > EXP_MASK {
        Some(if upper { *b"NAN" } else { *b"nan" })
    } else if magnitude == EXP_MASK {
        Some(if upper { *b"INF" } else { *b"inf" })
    } else {
        None
    }
}

/// The body of `%f` (without sign): `|x|` rounded to `prec` places, ties to
/// even, which is what glibc does in the default rounding mode. Digits
/// beyond what a double can have are zeros, written as a count to pad
/// with.
fn fixed_digits(magnitude: u64, prec: i64) -> (Vec<u8>, i64) {
    let exact = prec.min(MAX_FRAC_DIGITS);
    (fixed_text(magnitude, exact), prec - exact)
}

/// The significant digits of `|x|` rounded to `prec + 1` of them, and the
/// decimal exponent of the first: `|x| ~ d.ddd * 10^exp`. Zero has exponent
/// 0. Digits beyond what a double can have are zeros, given as a count.
fn exp_digits(magnitude: u64, prec: i64) -> (Vec<u8>, i64, i64) {
    let exact = prec.min(MAX_SIG_DIGITS);
    let (digits, exp) = sig_digits(magnitude, exact + 1);
    (digits, exp, prec - exact)
}

/// The exponent part of `%e`: the letter, a sign and at least two digits.
fn exponent_text(letter: u8, exp: i64) -> Vec<u8> {
    let mut v = Vec::new();
    v.push(letter);
    v.push(if exp < 0 { b'-' } else { b'+' });
    let digits = itoa(abs_u64(exp), 10, false);
    if digits.len() < 2 {
        v.push(b'0');
    }
    v.extend_from_slice(&digits);
    v
}

/// A float conversion's text after the sign: the body as bytes, then a run
/// of zeros to append that may be too long to hold, then the exponent.
struct FloatText {
    body: Vec<u8>,
    zeros: i64,
    tail: Vec<u8>,
}

/// `printf_fp.c` for `%f`, `%F`, `%e`, `%E`, `%g` and `%G`.
fn float(out: &mut Out, s: Spec, bits: u64) {
    let negative = bits & SIGN_BIT != 0;
    if let Some(word) = special_word(s, bits) {
        special(out, s, negative, word);
        return;
    }
    // The bits of |x|; a double crosses function boundaries as its bits.
    let magnitude = bits & !SIGN_BIT;
    let text = match s.conv {
        b'f' | b'F' => float_fixed(s, magnitude),
        b'e' | b'E' => float_exp(s, magnitude),
        _ => float_general(s, magnitude),
    };
    float_write(out, s, negative, &text);
}

/// The text of `%f` and `%F`.
fn float_fixed(s: Spec, magnitude: u64) -> FloatText {
    let prec = if s.prec < 0 { 6 } else { s.prec };
    let (mut body, zeros) = fixed_digits(magnitude, prec);
    if prec == 0 && s.alt {
        body.push(b'.');
    }
    FloatText {
        body,
        zeros,
        tail: Vec::new(),
    }
}

/// The text of `%e` and `%E`.
fn float_exp(s: Spec, magnitude: u64) -> FloatText {
    let prec = if s.prec < 0 { 6 } else { s.prec };
    let (digits, exp, extra) = exp_digits(magnitude, prec);
    let mut body = Vec::new();
    body.push(digits[0]);
    if prec > 0 || s.alt {
        body.push(b'.');
    }
    body.extend_from_slice(&digits[1..]);
    FloatText {
        body,
        zeros: extra,
        tail: exponent_text(if s.conv == b'E' { b'E' } else { b'e' }, exp),
    }
}

/// The text of `%g` and `%G`: P significant digits; the style follows the
/// exponent X of the %e conversion with precision P - 1.
fn float_general(s: Spec, magnitude: u64) -> FloatText {
    let p = if s.prec < 0 {
        6
    } else if s.prec == 0 {
        1
    } else {
        s.prec
    };
    let (digits, exp, extra) = exp_digits(magnitude, p - 1);
    let mut text = if p > exp && exp >= -4 {
        let (body, zeros) = fixed_digits(magnitude, p - 1 - exp);
        FloatText {
            body,
            zeros,
            tail: Vec::new(),
        }
    } else {
        let mut body = Vec::new();
        body.push(digits[0]);
        body.push(b'.');
        body.extend_from_slice(&digits[1..]);
        FloatText {
            body,
            zeros: extra,
            tail: exponent_text(if s.conv == b'G' { b'E' } else { b'e' }, exp),
        }
    };
    if s.alt {
        general_alt(&mut text, magnitude, p, exp);
    } else {
        // Trailing zeros go, and then a point with nothing after it.
        text.zeros = 0;
        trim_fraction(&mut text.body);
    }
    text
}

/// `%#g`: the point stays, even with nothing after it.
fn general_alt(text: &mut FloatText, magnitude: u64, p: i64, exp: i64) {
    if exp == p && exp_digits(magnitude, MAX_SIG_DIGITS).1 == p - 1 {
        // glibc chose the %f style before rounding, and rounding
        // carried into a new digit: it then switches to the %e
        // style but keeps only as many fraction digits as the %f
        // style had, none. So `%#g` of 999999.5 is "1.e+06", where
        // ISO C asks for "1.00000e+06".
        let mut body = Vec::new();
        body.extend_from_slice(b"1.");
        text.body = body;
        text.zeros = 0;
    } else if !has_point(&text.body) {
        text.body.push(b'.');
    }
}

/// Drops the trailing zeros of a fraction, and then a point with nothing
/// after it. A body without a point is left as it is.
fn trim_fraction(body: &mut Vec<u8>) {
    if !has_point(body) {
        return;
    }
    let mut n = body.len();
    while n > 0 && body[n - 1] == b'0' {
        n -= 1;
    }
    if n > 0 && body[n - 1] == b'.' {
        n -= 1;
    }
    body.resize(n, 0);
}

/// Whether `body` holds a decimal point.
fn has_point(body: &[u8]) -> bool {
    let mut found = false;
    let mut i = 0;
    while !found && i < body.len() {
        found = body[i] == b'.';
        i += 1;
    }
    found
}

/// Writes a float conversion's sign and `text`, padded to the width.
fn float_write(out: &mut Out, s: Spec, negative: bool, text: &FloatText) {
    let sign = sign_char(s, negative);
    let mut width = s.width;
    if sign.is_some() {
        width = sub(width, 1);
    }
    width = sub(
        width,
        text.body.len() as i64 + text.zeros + text.tail.len() as i64,
    );
    if !s.left && s.pad != b'0' {
        out.pad(s.pad, width.into());
    }
    if let Some(b) = sign {
        out.put(b);
    }
    if !s.left && s.pad == b'0' {
        out.pad(b'0', width.into());
    }
    out.write(&text.body);
    out.pad(b'0', text.zeros);
    out.write(&text.tail);
    if s.left {
        out.pad(s.pad, width.into());
    }
}

/// Adds one to the hex digits `digits` in place, as `printf_fphex.c` rounds
/// up. Returns whether it carried out of the first digit.
fn hex_increment(digits: &mut [u8], conv: u8) -> bool {
    let mut cnt = digits.len();
    while cnt > 0 {
        cnt -= 1;
        let ch = digits[cnt];
        if ch == b'9' {
            // '9' + 1 is the letter a, in the case of the conversion.
            digits[cnt] = conv;
            return false;
        } else if crate::clib::tolower(ch) < b'f' {
            digits[cnt] += 1;
            return false;
        }
        digits[cnt] = b'0';
    }
    true
}

/// The digits of `%a`: the leading digit, the 13 hex digits of the stored
/// mantissa (rounded to the precision), how many of them are significant,
/// and the precision to print.
struct HexDigits {
    leading: u8,
    numstr: Vec<u8>,
    numend: usize,
    precision: i64,
}

/// `printf_fphex.c` for `%a` and `%A`.
fn float_hex(out: &mut Out, s: Spec, bits: u64) {
    let negative = bits & SIGN_BIT != 0;
    if let Some(word) = special_word(s, bits) {
        special(out, s, negative, word);
        return;
    }
    let biased = ((bits & EXP_MASK) >> 52) as i64;
    let mant = bits & MANT_MASK;
    let (exponent, expnegative) = hex_exponent(biased, mant == 0);
    let d = hex_digits(s, mant, biased);
    hex_write(out, s, negative, &d, exponent, expnegative);
}

/// The binary exponent `%a` prints for a double whose biased exponent is
/// `biased`, as its magnitude and whether it is negative.
fn hex_exponent(biased: i64, zero_mantissa: bool) -> (i64, bool) {
    if biased == 0 {
        if zero_mantissa {
            (0, false)
        } else {
            (1022, true)
        }
    } else if biased >= 1023 {
        (biased - 1023, false)
    } else {
        (1023 - biased, true)
    }
}

/// The digits `%a` prints for the stored mantissa `mant`, rounded to the
/// precision to nearest, ties to even.
fn hex_digits(s: Spec, mant: u64, biased: i64) -> HexDigits {
    let mut numstr = itoa(mant, 16, s.conv == b'A');
    while numstr.len() < 13 {
        numstr.insert(0, b'0');
    }
    let mut d = HexDigits {
        leading: if biased == 0 { b'0' } else { b'1' },
        numstr,
        numend: 0,
        precision: s.prec,
    };
    if mant == 0 {
        if d.precision == -1 {
            d.precision = 0;
        }
        return d;
    }
    let mut end = d.numstr.len();
    while d.numstr[end - 1] == b'0' {
        end -= 1;
    }
    d.numend = end;
    if d.precision == -1 {
        d.precision = end as i64;
    } else if hex_rounds_away(&d) && hex_increment(&mut d.numstr[..d.precision as usize], s.conv) {
        // All shown digits were f: the leading digit goes up. It is 0
        // (subnormal) or 1 here, so glibc's cases for a leading 9 or f,
        // which also move the exponent, cannot occur.
        d.leading += 1;
    }
    d
}

/// Whether cutting `d` to its precision rounds away from zero: to nearest,
/// ties to even.
fn hex_rounds_away(d: &HexDigits) -> bool {
    if d.precision < 0 || (d.precision as usize) >= d.numend {
        return false;
    }
    let p = d.precision as usize;
    let last = if p > 0 { d.numstr[p - 1] } else { d.leading };
    let last_value = crate::clib::digit_value(last);
    let next_value = crate::clib::digit_value(d.numstr[p]);
    // Below half, rounds down; above half or odd, up; at exactly half
    // (no bit after the next digit's top one), to even.
    if next_value < 8 {
        false
    } else if last_value & 1 == 1 || next_value & 7 != 0 {
        true
    } else {
        p + 1 < d.numend
    }
}

/// Writes the leading digit of `d`, the point if `point`, and the
/// fraction digits, padded with zeros to the precision.
fn hex_number(out: &mut Out, d: &HexDigits, point: bool) {
    out.put(d.leading);
    if point {
        out.put(b'.');
    }
    if d.precision > 0 {
        let shown = d.numend.min(d.precision as usize);
        out.write(&d.numstr[..shown]);
        out.pad(b'0', d.precision - d.numend as i64);
    }
}

/// Writes `%a` of the digits `d` and the exponent, padded to the width.
fn hex_write(
    out: &mut Out,
    s: Spec,
    negative: bool,
    d: &HexDigits,
    exponent: i64,
    expnegative: bool,
) {
    let upper = s.conv == b'A';
    let sign = sign_char(s, negative);
    let point = d.precision > 0 || s.alt;
    let expstr = itoa(exponent as u64, 10, false);
    let mut width = sub(
        s.width,
        i64::from(sign.is_some()) + 2 + 1 + d.precision + 1 + 1,
    );
    width = sub(width, expstr.len() as i64);
    if point {
        width = sub(width, 1);
    }
    if !s.left && s.pad != b'0' {
        out.pad(b' ', width.into());
    }
    if let Some(b) = sign {
        out.put(b);
    }
    out.put(b'0');
    out.put(if upper { b'X' } else { b'x' });
    if !s.left && s.pad == b'0' {
        out.pad(b'0', width.into());
    }
    hex_number(out, d, point);
    out.put(if upper { b'P' } else { b'p' });
    out.put(if expnegative { b'-' } else { b'+' });
    out.write(&expstr);
    if s.left && s.pad != b'0' {
        out.pad(s.pad, width.into());
    }
}
