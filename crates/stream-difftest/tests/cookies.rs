//! Differential tests of `stream/cookies.c`: each test runs mpv's C and its
//! port on the same generated inputs and compares every result and output.

#![expect(
    clippy::expect_used,
    reason = "a test that meets a surprise should fail there"
)]
#![expect(
    clippy::cast_possible_truncation,
    reason = "the generated inputs wrap and lose digits on purpose"
)]
#![cfg_attr(
    not(mpv_build),
    expect(
        unused_crate_dependencies,
        reason = "without mpv's build the tests are not compiled, and they are what use the crates"
    )
)]
#![cfg(mpv_build)]

use std::os::unix::ffi::OsStrExt as _;
use std::path::PathBuf;

use rmpv_misc::clib::strlen;
use rmpv_misc_difftest::input::{self, Rng};
use rmpv_stream::cookies::{self, CookieListType};
use rmpv_stream::real::RealHost;
use rmpv_stream_difftest::cookies::{self as c, Cookie};
use rmpv_stream_difftest::network::Env;
use rmpv_stream_difftest::{N, run};

/// One column of a cookie line: bytes above 31, now and then with one of
/// the bytes that end a column in it.
fn column(rng: &mut Rng) -> Vec<u8> {
    let mut col = match rng.below(8) {
        0 => Vec::new(),
        1 => rng
            .pick(&[b"TRUE".as_slice(), b"FALSE", b"true", b"t", b"T", b"x"])
            .to_vec(),
        2 => b".example.com".to_vec(),
        3 => b"/".to_vec(),
        _ => (0..rng.below(8))
            .map(|_| 32 + rng.below(95) as u8)
            .collect(),
    };
    if rng.chance(24) {
        let at = rng.below(col.len() + 1);
        col.insert(at, rng.pick(&[0, 1, 9, 10, 13, 31, 0x7f, 0x80, 0xff, 0xc3]));
    }
    col
}

/// A line of a cookie file, mostly with seven columns, without its line
/// break.
fn cookie_line(rng: &mut Rng) -> Vec<u8> {
    let columns = match rng.below(8) {
        0 => rng.below(7),
        1 => 8 + rng.below(8),
        _ => 7,
    };
    let mut line = Vec::new();
    for n in 0..columns {
        if n > 0 {
            line.push(if rng.chance(40) { b' ' } else { b'\t' });
        }
        line.extend(column(rng));
    }
    line
}

/// The text of a cookie file: lines of seven columns, and lines that are
/// not.
fn cookie_text(rng: &mut Rng) -> Vec<u8> {
    let mut text = Vec::new();
    for _ in 0..rng.below(5) {
        match rng.below(10) {
            0 => text.extend_from_slice(b"# Netscape HTTP Cookie File"),
            1 => text.extend(input::bytes(rng, 16)),
            _ => text.extend(cookie_line(rng)),
        }
        text.extend_from_slice(rng.pick(&[b"\n".as_slice(), b"\n", b"\n", b"\r\n", b"", b"\n\n"]));
    }
    text
}

/// The C list, from its head, as the port holds it: in file order.
fn in_file_order(list: Vec<Cookie>) -> Vec<CookieListType> {
    list.into_iter()
        .rev()
        .map(|c| CookieListType {
            name: c.name,
            value: c.value,
            domain: c.domain,
            path: c.path,
            secure: c.secure,
        })
        .collect()
}

/// A URL that mpv's `stream_read_file2` reads `data` from, with no file.
fn hex_url(data: &[u8]) -> Vec<u8> {
    let mut url = b"hex://".to_vec();
    for b in data {
        url.extend(format!("{b:02x}").into_bytes());
    }
    url
}

#[test]
fn col_dup() {
    run("col_dup", 300, N, |rng| {
        let src = if rng.chance(2) {
            column(rng)
        } else {
            input::bytes(rng, 12)
        };
        assert_eq!(c::col_dup(&src), cookies::col_dup(&src), "{src:?}");
    });
}

#[test]
fn parse_line() {
    run("parse_line", 301, N, |rng| {
        let data = cookie_text(rng);
        // `*ptr` and the entries of `cols` point into the C string.
        let end = strlen(&data);
        let ptr = if rng.chance(3) { 0 } else { rng.below(end + 1) };
        let mut cols = [0; 7];
        for col in &mut cols {
            *col = rng.below(end + 1);
        }
        let want = c::parse_line(&data, ptr, cols);
        let got = cookies::parse_line(&data, ptr, cols);
        assert_eq!(want, got, "{data:?} {ptr}");
    });
}

/// `load_cookies_from` after its read: the C reads the text from a `hex://`
/// URL, the port takes it as bytes.
#[test]
fn load_cookies_from_data() {
    let env = Env::new(b"auto");
    let mut cookies_seen = 0;
    run("load_cookies_from (text from hex://)", 302, N, |rng| {
        let data = cookie_text(rng);
        let want = in_file_order(c::load_cookies_from(&env, &hex_url(&data)));
        let got = cookies::load_cookies_from_data(&data);
        assert_eq!(want, got, "{data:?}");
        if rng.chance(8) {
            let read = cookies::load_cookies_from(
                &mut RealHost,
                &env.r.global,
                &env.r.log,
                &hex_url(&data),
            );
            assert_eq!(want, read, "{data:?}, read from hex://");
        }
        cookies_seen += got.len();
    });
    assert!(cookies_seen > N / 2, "only {cookies_seen} cookies parsed");
}

/// The loop of `cookies_lavf`, on the same texts.
#[test]
fn cookies_lavf_list() {
    let env = Env::new(b"auto");
    run("cookies_lavf (text from hex://)", 303, N, |rng| {
        let data = cookie_text(rng);
        let want = c::cookies_lavf(&env, Some(&hex_url(&data)));
        let got = cookies::cookies_lavf_list(&cookies::load_cookies_from_data(&data));
        assert_eq!(want, got, "{data:?}");
    });
}

/// A directory of this test's own under the system's temporary directory.
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rmpv-stream-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the scratch directory");
    dir
}

fn both_agree(env: &Env, file: &[u8]) {
    let want = c::load_cookies_from(env, file);
    assert_eq!(
        in_file_order(want),
        cookies::load_cookies_from(&mut RealHost, &env.r.global, &env.r.log, file),
        "{file:?}"
    );
    let want = c::cookies_lavf(env, Some(file));
    assert_eq!(
        want,
        cookies::cookies_lavf(&mut RealHost, &env.r.global, &env.r.log, file),
        "{file:?}"
    );
}

/// `load_cookies_from` and `cookies_lavf` on files: 2,000 generated ones,
/// which is as many as the file system makes quick, and the cases the read
/// decides: no file, a directory, an empty file, a file of exactly the
/// largest size and one a byte larger, and no file name.
#[test]
fn cookies_lavf() {
    let env = Env::new(b"auto");
    let dir = scratch_dir("cookies");
    let path = dir.join("cookies.txt");
    let file = path.as_os_str().as_bytes().to_vec();

    both_agree(&env, &file);
    both_agree(&env, dir.as_os_str().as_bytes());

    let line = b".example.com\tTRUE\t/\tTRUE\t0\tname\tvalue\n";
    for size in [0, 1_000_000, 1_000_001] {
        let mut text = line.repeat(size / line.len());
        text.resize(size, b'\n');
        std::fs::write(&path, &text).expect("write the cookie file");
        both_agree(&env, &file);
        let cookies =
            cookies::load_cookies_from(&mut RealHost, &env.r.global, &env.r.log, &file).len();
        assert_eq!(
            cookies,
            if size == 1_000_000 {
                size / line.len()
            } else {
                0
            }
        );
    }

    run(
        "load_cookies_from, cookies_lavf (files)",
        304,
        2000,
        |rng| {
            std::fs::write(&path, cookie_text(rng)).expect("write the cookie file");
            both_agree(&env, &file);
        },
    );

    assert_eq!(c::cookies_lavf(&env, None), b"");
    assert_eq!(
        c::cookies_lavf(&env, Some(b"")),
        cookies::cookies_lavf(&mut RealHost, &env.r.global, &env.r.log, b"")
    );
    // A file name is a C string: it ends at a NUL byte.
    let mut longer = file.clone();
    longer.extend_from_slice(b"\0x");
    assert_eq!(
        cookies::cookies_lavf(&mut RealHost, &env.r.global, &env.r.log, &file),
        cookies::cookies_lavf(&mut RealHost, &env.r.global, &env.r.log, &longer)
    );
    assert_ne!(
        cookies::cookies_lavf(&mut RealHost, &env.r.global, &env.r.log, &file),
        b""
    );

    std::fs::remove_dir_all(&dir).expect("remove the scratch directory");
}
