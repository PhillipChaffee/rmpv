//! The arguments of a C variadic function, as the `dt_*` wrappers of the
//! shims take them: integer and pointer arguments in slots of 64 bits,
//! `double`s apart. `shim/dt_slots.h` passes them on.

use std::ffi::{c_double, c_long};

use rmpv_misc::cprintf::CArg;
use rmpv_misc_difftest::input::cstring;

/// The slots, and the C strings that some of them point to.
#[derive(Debug)]
pub struct Slots {
    /// Integer and pointer arguments, in order.
    pub ints: [c_long; 24],
    /// `double` arguments, in order.
    pub dbls: [c_double; 8],
    /// What the pointers point to.
    _strings: Vec<Vec<u8>>,
}

impl Slots {
    /// The slots of `args`.
    ///
    /// # Panics
    ///
    /// With more than 24 arguments or more than 8 `double`s among them.
    #[must_use]
    pub fn of(args: &[CArg<'_>]) -> Self {
        let mut ints = [0; 24];
        let mut dbls = [0.0; 8];
        let mut strings = Vec::new();
        let (mut n_int, mut n_dbl) = (0, 0);
        for a in args {
            ints[n_int] = match *a {
                CArg::Double(v) => {
                    dbls[n_dbl] = f64::from_bits(v);
                    n_dbl += 1;
                    continue;
                }
                CArg::Int(v) => c_long::from(v),
                CArg::UInt(v) => c_long::from(v),
                CArg::Long(v) => v,
                CArg::ULong(v) => v as c_long,
                CArg::Ptr(v) => v as c_long,
                CArg::Str(None) => 0,
                CArg::Str(Some(s)) => {
                    strings.push(cstring(s));
                    strings.last().unwrap().as_ptr().expose_provenance() as c_long
                }
            };
            n_int += 1;
        }
        Self {
            ints,
            dbls,
            _strings: strings,
        }
    }
}
