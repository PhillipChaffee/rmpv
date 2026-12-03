//! `vsscanf` as glibc 2.39 behaves in the "C" locale, for `bstr_sscanf`.
//!
//! mpv's build calls `__isoc23_vsscanf` (glibc's C23 entry point, see trap 1
//! in `docs/pilot-misc-rust.md`): `%i` accepts a `0b` prefix and `%b` reads
//! binary. The interpreter follows `stdio-common/vfscanf-internal.c`
//! statement by statement, including where it reads one character more than
//! it uses, so that `%n` and the assignment count come out the same.
//!
//! Each C pointer argument is a [`ScanArg`]. What the port does not model is
//! refused with [`ScanfError::Unsupported`]: positional arguments (`%1$d`),
//! the `I` flag, the `m` allocation flag, the `wN` length modifiers, wide
//! characters and strings (`%lc`, `%ls`, `%l[`, `%C`, `%S`), `long double`
//! (`%Lf`), and `%p`. An argument of the wrong kind, or a missing one, is
//! undefined behaviour in C and is refused with [`ScanfError::BadArgument`],
//! but only when glibc would read the argument: like the C, a conversion
//! that fails before it assigns takes nothing.
//!
//! Charon is told to leave this module out, as it holds `f32` and `f64`.

use crate::cfloat::{strtod, strtof};
use crate::clib::{cstr_at, digit_value, isspace, scan_integer};

/// One pointer argument of a `scanf` call. A conversion writes through the
/// pointer of its width whatever its signedness, as the C does.
#[derive(Debug)]
pub enum ScanArg<'a> {
    /// `signed char *` (`%hhd`, `%hhn`).
    I8(&'a mut i8),
    /// `unsigned char *` (`%hhu`, `%hhx`).
    U8(&'a mut u8),
    /// `short *` (`%hd`, `%hn`).
    I16(&'a mut i16),
    /// `unsigned short *` (`%hu`).
    U16(&'a mut u16),
    /// `int *` (`%d`, `%i`, `%n`).
    I32(&'a mut i32),
    /// `unsigned int *` (`%u`, `%x`, `%o`, `%b`).
    U32(&'a mut u32),
    /// `long *` and `long long *` (`%ld`, `%lld`, `%zd`, `%jd`, `%ln`).
    I64(&'a mut i64),
    /// `unsigned long *` and `unsigned long long *` (`%lu`, `%zu`).
    U64(&'a mut u64),
    /// `float *` (`%f`, `%e`, `%g`, `%a`).
    F32(&'a mut f32),
    /// `double *` (`%lf`, and `%zf`, `%jf`, `%tf`, which glibc reads alike).
    F64(&'a mut f64),
    /// `char *` for `%s`, `%c` and `%[`: the port sets the `Vec` to the
    /// bytes stored. The C writes them at the start of the caller's buffer,
    /// followed by a NUL for `%s` and `%[`.
    Bytes(&'a mut Vec<u8>),
}

/// Why [`vsscanf`] did not run to its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanfError {
    /// The conversion at this byte offset of the format is outside what the
    /// port models (see the module documentation).
    Unsupported(usize),
    /// The argument with this index is missing, or is not of the kind its
    /// conversion writes. In C this is undefined behaviour.
    BadArgument(usize),
}

/// `EOF`.
const EOF: i32 = -1;

/// The input as glibc's `inchar` and `ungetc` see it: a cursor, the last
/// character read (`None` for `EOF`, which sticks once read), and
/// `read_in`, the count `%n` reports.
struct Input<'s> {
    s: &'s [u8],
    pos: usize,
    c: Option<u8>,
    read_in: usize,
}

impl Input<'_> {
    /// `inchar()`.
    fn inchar(&mut self) -> Option<u8> {
        self.c?;
        let b = cstr_at(self.s, self.pos);
        if b == 0 {
            self.c = None;
        } else {
            self.pos += 1;
            self.read_in += 1;
            self.c = Some(b);
        }
        self.c
    }

    /// `ungetc(c, s)`: pushes back the last character unless it was `EOF`.
    fn ungetc(&mut self) {
        if self.c.is_some() {
            self.pos -= 1;
            self.read_in -= 1;
        }
    }
}

/// How a directive ended: glibc's `conv_error()` and `input_error()`, or a
/// refusal of the port.
enum Stop {
    Conv,
    Input,
    Refused(ScanfError),
}

impl From<ScanfError> for Stop {
    fn from(e: ScanfError) -> Self {
        Self::Refused(e)
    }
}

/// glibc's conversion flags that matter in the "C" locale.
#[expect(
    clippy::struct_excessive_bools,
    reason = "glibc's own flag bits; `hh`, `h` and `l` exclude each other"
)]
#[derive(Clone, Copy, Default)]
struct Flags {
    suppress: bool,
    char_: bool,
    short: bool,
    long: bool,
    long_double: bool,
}

fn is_digit(c: u8) -> bool {
    c >= b'0' && c <= b'9'
}

fn is_xdigit(c: u8) -> bool {
    digit_value(c) < 16
}

/// glibc's `read_int`: `None` above `INT_MAX`.
fn read_int(f: &[u8], i: &mut usize) -> Option<i32> {
    let mut v: Option<i32> = Some(0);
    while is_digit(cstr_at(f, *i)) {
        let d = (cstr_at(f, *i) - b'0') as i32;
        v = v
            .and_then(|n| n.checked_mul(10))
            .and_then(|n| n.checked_add(d));
        *i += 1;
    }
    v
}

struct Args<'a, 'b> {
    list: &'b mut [ScanArg<'a>],
    next: usize,
}

impl<'a> Args<'a, '_> {
    /// `ARG (type *)`: the next argument.
    fn take(&mut self) -> Result<(usize, &mut ScanArg<'a>), ScanfError> {
        let i = self.next;
        self.next += 1;
        match self.list.get_mut(i) {
            Some(a) => Ok((i, a)),
            None => Err(ScanfError::BadArgument(i)),
        }
    }

    /// Stores an integer through a pointer of the width `flags` select.
    fn store_int(&mut self, flags: Flags, v: u64) -> Result<(), ScanfError> {
        let (i, arg) = self.take()?;
        match arg {
            ScanArg::I64(p) if flags.long => **p = v as i64,
            ScanArg::U64(p) if flags.long => **p = v,
            ScanArg::I16(p) if !flags.long && flags.short => **p = v as i16,
            ScanArg::U16(p) if !flags.long && flags.short => **p = v as u16,
            ScanArg::I32(p) if !flags.long && !flags.short && !flags.char_ => **p = v as i32,
            ScanArg::U32(p) if !flags.long && !flags.short && !flags.char_ => **p = v as u32,
            ScanArg::I8(p) if !flags.long && !flags.short && flags.char_ => **p = v as i8,
            ScanArg::U8(p) if !flags.long && !flags.short && flags.char_ => **p = v as u8,
            _ => return Err(ScanfError::BadArgument(i)),
        }
        Ok(())
    }

    fn bytes(&mut self) -> Result<&mut Vec<u8>, ScanfError> {
        match self.take()? {
            (_, ScanArg::Bytes(v)) => Ok(v),
            (i, _) => Err(ScanfError::BadArgument(i)),
        }
    }
}

/// `sscanf(s, fmt, args...)` with the arguments in `args`; `s` and `fmt`
/// are C strings. Returns what the C returns: the number of assignments,
/// or `EOF` (-1) if the input ended before the first one.
///
/// # Errors
///
/// The port's refusals; see [`ScanfError`].
pub fn vsscanf(s: &[u8], fmt: &[u8], args: &mut [ScanArg<'_>]) -> Result<i32, ScanfError> {
    let mut input = Input {
        s,
        pos: 0,
        c: Some(0),
        read_in: 0,
    };
    let mut args = Args {
        list: args,
        next: 0,
    };
    let mut done: i32 = 0;
    let mut skip_space = false;
    let mut f = 0;
    while cstr_at(fmt, f) != 0 {
        let r = directive(
            &mut input,
            fmt,
            &mut f,
            &mut args,
            &mut done,
            &mut skip_space,
        );
        match r {
            Ok(()) => {}
            Err(Stop::Conv) => return Ok(done),
            Err(Stop::Input) => return Ok(if done == 0 { EOF } else { done }),
            Err(Stop::Refused(e)) => return Err(e),
        }
    }
    // glibc then eats trailing white space, which nothing can observe.
    Ok(done)
}

/// A byte of the format other than `%`.
fn literal(input: &mut Input<'_>, fc: u8, skip_space: &mut bool) -> Result<(), Stop> {
    // A byte above 0x7f is no multibyte character in the "C" locale, so
    // glibc treats it as an ordinary one.
    if isspace(fc) {
        *skip_space = true;
        return Ok(());
    }
    let mut c = input.inchar().ok_or(Stop::Input)?;
    if *skip_space {
        while isspace(c) {
            c = input.inchar().ok_or(Stop::Input)?;
        }
        *skip_space = false;
    }
    if c != fc {
        input.ungetc();
        return Err(Stop::Conv);
    }
    Ok(())
}

/// One character of the field width used up: a width of -1 (none) stays.
fn use_one(width: &mut i32) {
    if *width > 0 {
        *width -= 1;
    }
}

/// The flags, width and length modifier of the conversion that starts at
/// `fmt[start]` (`%`); `*f` is just after the `%` and is left on the
/// conversion character. A width of -1 means none.
fn parse_spec(fmt: &[u8], f: &mut usize, start: usize) -> Result<(Flags, i32), Stop> {
    let mut flags = Flags::default();
    let mut width = parse_width(fmt, f, start, &mut flags)?;
    if width == 0 {
        width = -1;
    }
    parse_length(fmt, f, start, &mut flags)?;
    Ok((flags, width))
}

/// The flags and width at `fmt[*f]`; 0 for no width, -1 above `INT_MAX`.
fn parse_width(fmt: &[u8], f: &mut usize, start: usize, flags: &mut Flags) -> Result<i32, Stop> {
    // A number right after the % is a position if a $ follows, else the
    // width; in the second case the * and ' flags are not looked for.
    if is_digit(cstr_at(fmt, *f)) {
        let n = read_int(fmt, f);
        if cstr_at(fmt, *f) == b'$' {
            return Err(Stop::Refused(ScanfError::Unsupported(start)));
        }
        return Ok(n.unwrap_or(-1));
    }
    loop {
        match cstr_at(fmt, *f) {
            b'*' => flags.suppress = true,
            // Grouping: the "C" locale has no thousands separator.
            b'\'' => {}
            b'I' => return Err(Stop::Refused(ScanfError::Unsupported(start))),
            _ => break,
        }
        *f += 1;
    }
    if is_digit(cstr_at(fmt, *f)) {
        return Ok(read_int(fmt, f).unwrap_or(-1));
    }
    Ok(0)
}

/// The length modifier at `fmt[*f]`, if any.
fn parse_length(fmt: &[u8], f: &mut usize, start: usize, flags: &mut Flags) -> Result<(), Stop> {
    match cstr_at(fmt, *f) {
        b'h' => {
            *f += 1;
            if cstr_at(fmt, *f) == b'h' {
                *f += 1;
                flags.char_ = true;
            } else {
                flags.short = true;
            }
        }
        b'l' => {
            *f += 1;
            if cstr_at(fmt, *f) == b'l' {
                *f += 1;
                flags.long_double = true;
            }
            flags.long = true;
        }
        b'q' | b'L' => {
            *f += 1;
            flags.long_double = true;
            flags.long = true;
        }
        // size_t, intmax_t and ptrdiff_t are as wide as long on LP64.
        b'z' | b'j' | b't' => {
            *f += 1;
            flags.long = true;
        }
        b'm' | b'w' => return Err(Stop::Refused(ScanfError::Unsupported(start))),
        // `a` is a conversion, not a flag, in the C99 and later modes.
        _ => {}
    }
    Ok(())
}

/// One literal byte, white space run or conversion of the format.
fn directive(
    input: &mut Input<'_>,
    fmt: &[u8],
    f: &mut usize,
    args: &mut Args<'_, '_>,
    done: &mut i32,
    skip_space: &mut bool,
) -> Result<(), Stop> {
    let start = *f;
    let fc = cstr_at(fmt, *f);
    *f += 1;
    if fc != b'%' {
        return literal(input, fc, skip_space);
    }
    let (flags, width) = parse_spec(fmt, f, start)?;
    if cstr_at(fmt, *f) == 0 {
        return Err(Stop::Conv);
    }
    let fc = cstr_at(fmt, *f);
    *f += 1;
    if *skip_space || (fc != b'[' && fc != b'c' && fc != b'C' && fc != b'n') {
        skip_white(input);
        *skip_space = false;
    }
    let spec = Conversion {
        start,
        conv: fc,
        flags,
        width,
    };
    if convert(input, fmt, f, args, spec)? && !flags.suppress {
        *done += 1;
    }
    Ok(())
}

/// Eats white space. Reaching the end here is no error yet.
fn skip_white(input: &mut Input<'_>) {
    while input.c.is_some() {
        match input.inchar() {
            Some(c) if isspace(c) => {}
            _ => break,
        }
    }
    input.ungetc();
}

/// A parsed conversion: where its `%` is, its character, flags and width.
#[derive(Clone, Copy)]
struct Conversion {
    start: usize,
    conv: u8,
    flags: Flags,
    width: i32,
}

/// Runs the conversion `spec`. Returns whether it is one that counts as an
/// assignment unless suppressed.
fn convert(
    input: &mut Input<'_>,
    fmt: &[u8],
    f: &mut usize,
    args: &mut Args<'_, '_>,
    spec: Conversion,
) -> Result<bool, Stop> {
    let unsupported = Stop::Refused(ScanfError::Unsupported(spec.start));
    let Conversion {
        flags, width, conv, ..
    } = spec;
    match conv {
        b'%' => scan_percent(input).map(|()| false),
        b'n' => {
            if !flags.suppress {
                args.store_int(flags, input.read_in as u64)?;
            }
            Ok(false)
        }
        b'c' | b's' | b'[' if flags.long => Err(unsupported),
        b'c' => scan_chars(input, args, flags, width).map(|()| true),
        b's' => scan_string(input, args, flags, width).map(|()| true),
        b'[' => scan_set(input, fmt, f, args, flags, width).map(|()| true),
        b'x' | b'X' | b'o' | b'b' | b'u' | b'd' | b'i' => {
            let (base, signed) = integer_base(conv);
            scan_number(input, args, flags, width, base, signed).map(|()| true)
        }
        b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' if flags.long_double => {
            Err(unsupported)
        }
        b'e' | b'E' | b'f' | b'F' | b'g' | b'G' | b'a' | b'A' => {
            scan_float(input, args, flags, width).map(|()| true)
        }
        b'C' | b'S' | b'p' => Err(unsupported),
        // An unknown conversion character.
        _ => Err(Stop::Conv),
    }
}

/// `%%`: a literal `%` in the input.
fn scan_percent(input: &mut Input<'_>) -> Result<(), Stop> {
    let c = input.inchar().ok_or(Stop::Input)?;
    if c != b'%' {
        input.ungetc();
        return Err(Stop::Conv);
    }
    Ok(())
}

/// The base of an integer conversion (0 for `%i`, which reads a prefix)
/// and whether it is signed.
fn integer_base(conv: u8) -> (u32, bool) {
    match conv {
        b'x' | b'X' => (16, false),
        b'o' => (8, false),
        b'b' => (2, false),
        b'u' => (10, false),
        b'd' => (10, true),
        _ => (0, true),
    }
}

/// `%c`: `width` characters (1 if none was given), stored without a NUL.
fn scan_chars(
    input: &mut Input<'_>,
    args: &mut Args<'_, '_>,
    flags: Flags,
    width: i32,
) -> Result<(), Stop> {
    let mut width = if width == -1 { 1 } else { width };
    let mut out = if flags.suppress {
        None
    } else {
        Some(args.bytes()?)
    };
    let mut c = input.inchar().ok_or(Stop::Input)?;
    let mut stored = Vec::new();
    loop {
        stored.push(c);
        width -= 1;
        if width <= 0 {
            break;
        }
        match input.inchar() {
            Some(next) => c = next,
            None => break,
        }
    }
    if let Some(out) = out.as_mut() {
        **out = stored;
    }
    Ok(())
}

/// `%s`: characters up to white space.
fn scan_string(
    input: &mut Input<'_>,
    args: &mut Args<'_, '_>,
    flags: Flags,
    width: i32,
) -> Result<(), Stop> {
    let mut width = width;
    let mut out = if flags.suppress {
        None
    } else {
        Some(args.bytes()?)
    };
    let mut c = input.inchar().ok_or(Stop::Input)?;
    let mut stored = Vec::new();
    loop {
        if isspace(c) {
            input.ungetc();
            break;
        }
        stored.push(c);
        if width > 0 {
            width -= 1;
            if width == 0 {
                break;
            }
        }
        match input.inchar() {
            Some(next) => c = next,
            None => break,
        }
    }
    if let Some(out) = out.as_mut() {
        **out = stored;
    }
    Ok(())
}

/// `%[`: the set at `fmt[*f]`, then the longest run of characters in it.
fn scan_set(
    input: &mut Input<'_>,
    fmt: &[u8],
    f: &mut usize,
    args: &mut Args<'_, '_>,
    flags: Flags,
    width: i32,
) -> Result<(), Stop> {
    let mut out = if flags.suppress {
        None
    } else {
        Some(args.bytes()?)
    };
    let not_in = cstr_at(fmt, *f) == b'^';
    if not_in {
        *f += 1;
    }
    let set = parse_set(fmt, f)?;
    let now = input.read_in;
    let c = input.inchar().ok_or(Stop::Input)?;
    let stored = read_set_run(input, c, &set, not_in, width);
    if now == input.read_in {
        return Err(Stop::Conv);
    }
    if let Some(out) = out.as_mut() {
        **out = stored;
    }
    Ok(())
}

/// The members of the set at `fmt[*f]`, up to and past its `]`.
fn parse_set(fmt: &[u8], f: &mut usize) -> Result<[bool; 256], Stop> {
    let mut set = [false; 256];
    let first = cstr_at(fmt, *f);
    if first == b']' || first == b'-' {
        // Before any other character, these are members.
        set[first as usize] = true;
        *f += 1;
    }
    loop {
        let fc = cstr_at(fmt, *f);
        *f += 1;
        if fc == 0 {
            // The format ended inside the set.
            return Err(Stop::Conv);
        }
        if fc == b']' {
            return Ok(set);
        }
        add_member(&mut set, fmt, *f, fc);
    }
}

/// Adds the character `fc` of a set, just before `fmt[f]`, to `set`. A `-`
/// between two characters in order stands for the range from the one
/// before it up to the one after it, which the next round adds.
fn add_member(set: &mut [bool; 256], fmt: &[u8], f: usize, fc: u8) {
    let next = cstr_at(fmt, f);
    let before = if f >= 2 { cstr_at(fmt, f - 2) } else { 0 };
    if fc == b'-' && next != 0 && next != b']' && before <= next {
        for b in before..next {
            set[b as usize] = true;
        }
    } else {
        set[fc as usize] = true;
    }
}

/// The longest run, from `c` on, of characters in `set` (or not in it, if
/// `not_in`), at most `width` of them unless that is -1.
fn read_set_run(
    input: &mut Input<'_>,
    c: u8,
    set: &[bool; 256],
    not_in: bool,
    width: i32,
) -> Vec<u8> {
    let mut c = c;
    let mut width = width;
    let mut stored = Vec::new();
    loop {
        if set[c as usize] == not_in {
            input.ungetc();
            break;
        }
        stored.push(c);
        if width >= 0 {
            width -= 1;
            if width <= 0 {
                break;
            }
        }
        match input.inchar() {
            Some(next) => c = next,
            None => break,
        }
    }
    stored
}

/// glibc's `number:` label: `%d`, `%i`, `%u`, `%o`, `%x`, `%X` and `%b`.
fn scan_number(
    input: &mut Input<'_>,
    args: &mut Args<'_, '_>,
    flags: Flags,
    width: i32,
    base: u32,
    signed: bool,
) -> Result<(), Stop> {
    let mut n = NumberScan {
        width,
        base,
        buf: Vec::new(),
        cur: None,
    };
    let c = input.inchar().ok_or(Stop::Input)?;
    n.cur = Some(c);
    if c == b'-' || c == b'+' {
        n.buf.push(c);
        use_one(&mut n.width);
        n.cur = input.inchar();
    }
    if n.width != 0 && n.cur == Some(b'0') {
        n.prefix(input);
    }
    if n.base == 0 {
        n.base = 10;
    }
    n.digits(input);
    let buf = &n.buf;
    if buf.is_empty() || (buf.len() == 1 && (buf[0] == b'+' || buf[0] == b'-')) {
        input.ungetc();
        return Err(Stop::Conv);
    }
    input.ungetc();
    let value = integer_value(buf, n.base, signed);
    if !flags.suppress {
        args.store_int(flags, value)?;
    }
    Ok(())
}

/// The state of [`scan_number`]: the width left, the base (0 until a
/// prefix or its absence decides it), what was read, and the character
/// under the cursor.
struct NumberScan {
    width: i32,
    base: u32,
    buf: Vec<u8>,
    cur: Option<u8>,
}

impl NumberScan {
    /// The `0` under the cursor, and the `0x` or `0b` prefix it may start.
    fn prefix(&mut self, input: &mut Input<'_>) {
        use_one(&mut self.width);
        self.buf.push(b'0');
        self.cur = input.inchar();
        let lower = self.cur.map(|b| b.to_ascii_lowercase());
        if self.width != 0 && lower == Some(b'x') {
            if self.base == 0 {
                self.base = 16;
            }
            if self.base == 16 {
                use_one(&mut self.width);
                self.cur = input.inchar();
            }
        } else if self.width != 0 && lower == Some(b'b') && (self.base == 2 || self.base == 0) {
            // C23: a 0b prefix, for %b and for %i.
            self.base = 2;
            use_one(&mut self.width);
            self.cur = input.inchar();
        } else if self.base == 0 {
            self.base = 8;
        }
    }

    /// The digits of the base, while the width lasts.
    fn digits(&mut self, input: &mut Input<'_>) {
        while let Some(ch) = self.cur {
            if self.width == 0 || !is_base_digit(ch, self.base) {
                break;
            }
            self.buf.push(ch);
            use_one(&mut self.width);
            self.cur = input.inchar();
        }
    }
}

/// Whether `ch` is a digit in `base` (2, 8, 10 or 16).
fn is_base_digit(ch: u8, base: u32) -> bool {
    if base == 16 {
        is_xdigit(ch)
    } else {
        is_digit(ch) && ((ch - b'0') as u32) < base
    }
}

/// strtol (if `signed`) or strtoul on what was read, which is a sign and
/// digits, as the bits a conversion stores.
fn integer_value(buf: &[u8], base: u32, signed: bool) -> u64 {
    let (negative, acc, _, overflow) = scan_integer(buf, base as i32, false);
    let clamped = if signed {
        signed_clamp(negative, acc, overflow)
    } else {
        overflow.then_some(u64::MAX)
    };
    clamped.unwrap_or_else(|| {
        if negative {
            0_u64.wrapping_sub(acc)
        } else {
            acc
        }
    })
}

/// strtol's result where the magnitude `acc` is out of range: `LONG_MIN`
/// or `LONG_MAX`; `None` where it is in range.
fn signed_clamp(negative: bool, acc: u64, overflow: bool) -> Option<u64> {
    let limit: u64 = if negative { 1 << 63 } else { (1 << 63) - 1 };
    if !overflow && acc <= limit {
        None
    } else if negative {
        Some(i64::MIN as u64)
    } else {
        Some(i64::MAX as u64)
    }
}

/// Reads the next character for the float scanner: `None` where glibc's
/// test `width == 0 || inchar () == EOF` holds.
fn next_within(input: &mut Input<'_>, width: i32) -> Option<u8> {
    if width == 0 {
        return None;
    }
    input.inchar()
}

/// Matches the rest of a word (`nan`, `inf`, `inity`) case-insensitively,
/// as glibc does one character at a time; any mismatch is a `conv_error`.
fn scan_word(
    input: &mut Input<'_>,
    buf: &mut Vec<u8>,
    width: &mut i32,
    word: &[u8],
) -> Result<(), Stop> {
    for &want in word {
        let c = next_within(input, *width).ok_or(Stop::Conv)?;
        if c.to_ascii_lowercase() != want {
            return Err(Stop::Conv);
        }
        if *width > 0 {
            *width -= 1;
        }
        buf.push(c);
    }
    Ok(())
}

/// `nan`, `inf` or `infinity` after their first letter `c`, which is in
/// `buf` already.
fn scan_nan_inf(
    input: &mut Input<'_>,
    buf: &mut Vec<u8>,
    width: &mut i32,
    c: u8,
) -> Result<(), Stop> {
    if c.eq_ignore_ascii_case(&b'n') {
        return scan_word(input, buf, width, b"an");
    }
    scan_word(input, buf, width, b"nf")?;
    if *width != 0
        && let Some(c) = input.inchar()
    {
        if c.eq_ignore_ascii_case(&b'i') {
            if *width > 0 {
                *width -= 1;
            }
            buf.push(c);
            scan_word(input, buf, width, b"nity")?;
        } else {
            input.ungetc();
        }
    }
    Ok(())
}

/// `%e`, `%f`, `%g`, `%a` and their capitals.
fn scan_float(
    input: &mut Input<'_>,
    args: &mut Args<'_, '_>,
    flags: Flags,
    width: i32,
) -> Result<(), Stop> {
    let mut width = width;
    let mut buf: Vec<u8> = Vec::new();
    let mut c = input.inchar().ok_or(Stop::Input)?;
    use_one(&mut width);
    let got_sign = c == b'-' || c == b'+';
    if got_sign {
        buf.push(c);
        // Only before the first character is the end an input error.
        c = next_within(input, width).ok_or(Stop::Conv)?;
        use_one(&mut width);
    }
    if c.eq_ignore_ascii_case(&b'n') || c.eq_ignore_ascii_case(&b'i') {
        buf.push(c);
        scan_nan_inf(input, &mut buf, &mut width, c)?;
        return convert_float(&buf, args, flags);
    }
    let mut scan = FloatScan {
        hexa: false,
        exp_char: b'e',
        got_digit: false,
        got_dot: false,
        got_e: false,
    };
    let mut cur = Some(c);
    if width != 0 && c == b'0' {
        cur = scan.zero(input, &mut buf, &mut width);
    }
    loop {
        // glibc tests the character even after the end of the input; an
        // EOF matches nothing and is pushed back as nothing.
        if !scan.accept(cur, &mut buf) {
            input.ungetc();
            break;
        }
        cur = next_within(input, width);
        if cur.is_none() {
            break;
        }
        use_one(&mut width);
    }
    let sign = usize::from(got_sign);
    if buf.len() == sign || (scan.hexa && buf.len() == 2 + sign) {
        return Err(Stop::Conv);
    }
    convert_float(&buf, args, flags)
}

/// What [`scan_float`] has seen of a number so far.
#[expect(
    clippy::struct_excessive_bools,
    reason = "glibc's own state variables of the float scanner"
)]
struct FloatScan {
    hexa: bool,
    exp_char: u8,
    got_digit: bool,
    got_dot: bool,
    got_e: bool,
}

impl FloatScan {
    /// A leading `0`, which is in `buf` after this, and the `x` that may
    /// follow it. Returns the character after them.
    fn zero(&mut self, input: &mut Input<'_>, buf: &mut Vec<u8>, width: &mut i32) -> Option<u8> {
        buf.push(b'0');
        let cur = input.inchar();
        use_one(width);
        let Some(x) = cur.filter(|b| *width != 0 && b.eq_ignore_ascii_case(&b'x')) else {
            self.got_digit = true;
            return cur;
        };
        buf.push(x);
        self.hexa = true;
        self.exp_char = b'p';
        let cur = input.inchar();
        use_one(width);
        cur
    }

    /// A digit of the mantissa or exponent: hex ones too in a hex mantissa.
    fn is_digit(&self, ch: u8) -> bool {
        is_digit(ch) || (!self.got_e && self.hexa && is_xdigit(ch))
    }

    /// The sign right after the exponent marker `last`.
    fn is_exponent_sign(&self, ch: u8, last: Option<u8>) -> bool {
        self.got_e && last == Some(self.exp_char) && (ch == b'-' || ch == b'+')
    }

    /// The `e` or `p` after at least one digit.
    fn is_exponent_marker(&self, ch: u8) -> bool {
        self.got_digit && !self.got_e && ch.to_ascii_lowercase() == self.exp_char
    }

    /// Adds `ch` to `buf` if it continues the number; returns whether it
    /// did.
    fn accept(&mut self, ch: Option<u8>, buf: &mut Vec<u8>) -> bool {
        let Some(ch) = ch else {
            return false;
        };
        if self.is_digit(ch) {
            buf.push(ch);
            self.got_digit = true;
        } else if self.is_exponent_sign(ch, buf.last().copied()) {
            buf.push(ch);
        } else if self.is_exponent_marker(ch) {
            buf.push(self.exp_char);
            self.got_e = true;
            self.got_dot = true;
        } else if ch == b'.' && !self.got_dot {
            buf.push(b'.');
            self.got_dot = true;
        } else {
            return false;
        }
        true
    }
}

/// glibc's `scan_float:` label: `strtof` or `strtod` on what was read. It
/// may use less than all of it ("1e" is 1); a value is stored if it used
/// anything.
fn convert_float(buf: &[u8], args: &mut Args<'_, '_>, flags: Flags) -> Result<(), Stop> {
    let (bits, consumed) = if flags.long {
        let d = strtod(buf);
        (d.bits, d.consumed)
    } else {
        let (bits, consumed) = strtof(buf);
        (u64::from(bits), consumed)
    };
    if consumed == 0 {
        return Err(Stop::Conv);
    }
    if flags.suppress {
        return Ok(());
    }
    match (args.take()?, flags.long) {
        ((_, ScanArg::F64(p)), true) => **p = f64::from_bits(bits),
        ((_, ScanArg::F32(p)), false) => **p = f32::from_bits(bits as u32),
        ((i, _), _) => return Err(ScanfError::BadArgument(i).into()),
    }
    Ok(())
}
