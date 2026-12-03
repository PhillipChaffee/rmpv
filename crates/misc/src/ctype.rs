//! Port of `misc/ctype.h`: locale-independent character classes.
//!
//! The C helpers take `char`. Every caller passes a byte, and every range
//! tested lies below 0x80, so the sign of `char` never matters and the port
//! takes `u8`.

/// `mp_isprint`: true for every byte from the space (32) up, 0x7f and bytes from 0x80 included, as the C tests only the lower bound.
#[must_use]
pub fn mp_isprint(c: u8) -> bool {
    c >= 32
}

/// `mp_isspace`: space, form feed, newline, carriage return, tab or vertical tab.
#[must_use]
pub fn mp_isspace(c: u8) -> bool {
    c == b' ' || c == 0x0c || c == b'\n' || c == b'\r' || c == b'\t' || c == 0x0b
}

/// `mp_isupper`: an ASCII capital letter.
#[must_use]
pub fn mp_isupper(c: u8) -> bool {
    c >= b'A' && c <= b'Z'
}

/// `mp_islower`: an ASCII small letter.
#[must_use]
pub fn mp_islower(c: u8) -> bool {
    c >= b'a' && c <= b'z'
}

/// `mp_isdigit`: an ASCII decimal digit.
#[must_use]
pub fn mp_isdigit(c: u8) -> bool {
    c >= b'0' && c <= b'9'
}

/// `mp_isalpha`: an ASCII letter.
#[must_use]
pub fn mp_isalpha(c: u8) -> bool {
    mp_isupper(c) || mp_islower(c)
}

/// `mp_isalnum`: an ASCII letter or decimal digit.
#[must_use]
pub fn mp_isalnum(c: u8) -> bool {
    mp_isalpha(c) || mp_isdigit(c)
}

/// `mp_tolower`: the small form of an ASCII capital letter; any other byte unchanged.
#[must_use]
pub fn mp_tolower(c: u8) -> u8 {
    if mp_isupper(c) { c - b'A' + b'a' } else { c }
}

/// `mp_toupper`: the capital form of an ASCII small letter; any other byte unchanged.
#[must_use]
pub fn mp_toupper(c: u8) -> u8 {
    if mp_islower(c) { c - b'a' + b'A' } else { c }
}
