//! Differential tests of `stream/network.c`: each test runs mpv's C and its
//! port on the same generated inputs and compares every result and output.

#![expect(
    clippy::indexing_slicing,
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

use rmpv_misc_difftest::input::{self, Rng};
use rmpv_stream::network::{self, IcyState, MpIcy, MpIcyWriteFn};
use rmpv_stream::real::RealHost;
use rmpv_stream::tags::{self, MpTags};
use rmpv_stream_difftest::network::{self as c, Env, Icy, IcyDump, Tags};
use rmpv_stream_difftest::{N, run};

/// Values of `--metadata-codepage`: the default, names of UTF-8, names the
/// build has no converter for, a forced one (`+`), and the empty string.
const CODEPAGES: [&[u8]; 10] = [
    b"auto",
    b"utf-8",
    b"UTF8",
    b"latin1",
    b"+utf8",
    b"+latin1",
    b"+",
    b"ascii",
    b"cp1252",
    b"utf-8-broken",
];

fn envs() -> Vec<(&'static [u8], Env)> {
    CODEPAGES.iter().map(|&cp| (cp, Env::new(cp))).collect()
}

fn dump(i: &MpIcy) -> IcyDump {
    IcyDump {
        metaint: i.metaint,
        data_read: i.data_read,
        state: match i.state {
            IcyState::Data => 0,
            IcyState::Len => 1,
            IcyState::Meta => 2,
        },
        meta_pending: i.meta_pending,
        meta_pos: i.meta_pos,
        meta_buf: i.meta_buf.to_vec(),
        headers: i.headers.clone(),
        packet: i.packet.clone(),
        dirty: i.dirty,
    }
}

fn tags_of(t: MpTags) -> Tags {
    (t.keys, t.values)
}

/// A header value: a number for `Icy-MetaInt`, or text.
fn header_value(rng: &mut Rng) -> Vec<u8> {
    match rng.below(6) {
        0 => rng.below(40).to_string().into_bytes(),
        1 => input::integer_text(rng),
        2 => input::utf8ish(rng, 12),
        3 => input::bytes(rng, 12),
        _ => input::text(rng, 12),
    }
}

/// A response header line, often one that starts with `Icy-`.
fn header_line(rng: &mut Rng) -> Vec<u8> {
    let name: &[u8] = match rng.below(12) {
        0 | 1 => b"Icy-MetaInt",
        2 => b"icy-metaint",
        3 => b"ICY-METAINT ",
        4 => b"Icy-Name",
        5 => b"icy-genre",
        6 => b"Icy-",
        7 => b"Icy",
        8 => b"Content-Type",
        9 => b"Icy-\0Br",
        10 => b"",
        _ => b"icy-url",
    };
    let mut line = if rng.chance(12) {
        input::bytes(rng, 8)
    } else {
        name.to_vec()
    };
    line.extend_from_slice(rng.pick(&[b":".as_slice(), b": ", b" : ", b":\t", b"", b"::"]));
    line.extend(header_value(rng));
    line.extend_from_slice(rng.pick(&[b"".as_slice(), b"", b" ", b"\r\n", b":x"]));
    line
}

/// An in-band metadata payload, often with a `StreamTitle`.
fn icy_packet(rng: &mut Rng) -> Vec<u8> {
    let mut p = Vec::new();
    if rng.chance(4) {
        p.extend_from_slice(b"StreamUrl='http://x/';");
    }
    match rng.below(8) {
        0 => return input::bytes(rng, 24),
        1 => {}
        2 => p.extend_from_slice(b"streamtitle='"),
        3 => p.extend_from_slice(b"StreamTitle="),
        _ => p.extend_from_slice(b"StreamTitle='"),
    }
    match rng.below(5) {
        0 => p.extend(input::bytes(rng, 16)),
        1 => p.extend(input::text(rng, 16)),
        2 => p.extend_from_slice(b"Caf\xe9 del Mar - \xdcber"),
        3 => p.extend_from_slice(b"\xef\xbb\xbfArtist - Title"),
        _ => p.extend(input::utf8ish(rng, 12)),
    }
    p.extend_from_slice(rng.pick(&[b"';".as_slice(), b"';", b"'", b";", b"", b"';';"]));
    if rng.chance(3) {
        p.extend_from_slice(b"StreamUrl='';");
    }
    p
}

/// A piece of a response body: a metadata block as a server frames it, a
/// length byte, or bytes that are data wherever they land.
fn body_piece(rng: &mut Rng) -> Vec<u8> {
    match rng.below(8) {
        0 | 1 => {
            let mut meta = icy_packet(rng);
            let blocks = meta.len().div_ceil(16).min(255);
            meta.resize(blocks * 16, 0);
            let mut out = vec![blocks as u8];
            out.extend(meta);
            out
        }
        2 => vec![0],
        3 => vec![rng.below(4) as u8],
        4 => input::bytes(rng, 300),
        5 => vec![b'd'; rng.below(64)],
        _ => input::text(rng, 40),
    }
}

struct Collect;

impl MpIcyWriteFn<Vec<Vec<u8>>> for Collect {
    fn call(&self, ctx: &mut Vec<Vec<u8>>, data: &[u8]) {
        ctx.push(data.to_vec());
    }
}

#[test]
fn mp_network_conf() {
    let want = c::network_defaults();
    let got = network::mp_network_conf_defaults();
    assert_eq!(want.cookies_enabled, got.cookies_enabled);
    assert_eq!(want.strings[0], got.cookies_file);
    assert_eq!(want.strings[1], got.useragent);
    assert_eq!(want.strings[2], got.referrer);
    assert_eq!(want.strings[3], got.tls_ca_file);
    assert_eq!(want.strings[4], got.tls_cert_file);
    assert_eq!(want.strings[5], got.tls_key_file);
    assert_eq!(want.strings[6], got.http_proxy);
    assert!(want.http_header_fields_null && got.http_header_fields.is_empty());
    assert_eq!(want.tls_verify, got.tls_verify);
    assert_eq!(want.timeout, got.timeout);
    run("mp_network_conf", 0, 1, |_| {});
}

#[test]
fn mp_icy_new() {
    run("mp_icy_new", 0, 1, |_| {
        assert_eq!(Icy::new().dump(), dump(&network::mp_icy_new()));
    });
}

#[test]
fn mp_icy_add_header() {
    run("mp_icy_add_header", 200, N, |rng| {
        let mut want = Icy::new();
        let mut got = network::mp_icy_new();
        for _ in 0..=rng.below(4) {
            let line = header_line(rng);
            want.add_header(&line);
            network::mp_icy_add_header(&mut got, &line);
            assert_eq!(want.dump(), dump(&got), "{line:?}");
            assert_eq!(want.active(), network::mp_icy_active(&got), "{line:?}");
        }
    });
}

/// One step of a session on both sides; panics where they differ.
fn icy_step(
    rng: &mut Rng,
    envs: &[(&[u8], Env)],
    want: &mut Icy,
    got: &mut MpIcy,
    log: &mut Vec<String>,
) {
    match rng.below(16) {
        0 => {
            let line = if rng.chance(2) {
                format!("Icy-MetaInt: {}", 1 + rng.below(48)).into_bytes()
            } else {
                header_line(rng)
            };
            log.push(format!("add_header {line:?}"));
            want.add_header(&line);
            network::mp_icy_add_header(got, &line);
        }
        1 => {
            if rng.chance(4) {
                log.push("reset".to_owned());
                want.reset();
                network::mp_icy_reset(got);
            }
        }
        2 | 3 => {
            let (cp, env) = &envs[rng.below(envs.len())];
            log.push(format!("get_metadata {cp:?}"));
            let w = want.get_metadata(env);
            let g = network::mp_icy_get_metadata(&mut RealHost, got, &env.r).map(tags_of);
            assert_eq!(w, g, "{log:#?}");
        }
        _ => {
            let mut buf = Vec::new();
            for _ in 0..rng.below(4) {
                buf.extend(body_piece(rng));
            }
            let len = if rng.chance(8) {
                rng.below(buf.len() + 1)
            } else {
                buf.len()
            };
            log.push(format!("process {:?}", &buf[..len]));
            let w = want.process(&buf, len);
            let mut g = Vec::new();
            network::mp_icy_process(got, &buf, len, &Collect, &mut g);
            assert_eq!(w, g, "{log:#?}");
        }
    }
    assert_eq!(want.dump(), dump(got), "{log:#?}");
    assert_eq!(want.active(), network::mp_icy_active(got), "{log:#?}");
}

/// Sessions of `mp_icy_add_header`, `mp_icy_reset`, `mp_icy_process`,
/// `mp_icy_get_metadata` and `mp_icy_active` in random order, with every
/// field of the state compared after each call. 20,000 sessions of up to 40
/// calls each.
#[test]
fn mp_icy_process() {
    let envs = envs();
    let mut calls = 0;
    run("mp_icy_process (sessions)", 201, N / 5, |rng| {
        let mut want = Icy::new();
        let mut got = network::mp_icy_new();
        let mut log = Vec::new();
        if !rng.chance(8) {
            let line = format!("icy-metaint:{}", 1 + rng.below(64)).into_bytes();
            want.add_header(&line);
            network::mp_icy_add_header(&mut got, &line);
        }
        for _ in 0..rng.below(41) {
            icy_step(rng, &envs, &mut want, &mut got, &mut log);
            calls += 1;
        }
    });
    run(
        "mp_icy_reset, mp_icy_active, mp_icy_get_metadata (calls in those sessions)",
        0,
        calls,
        |_| {},
    );
}

/// The header lines `mp_icy_add_header` collects, and lines it would not.
fn icy_headers(rng: &mut Rng) -> Vec<u8> {
    let mut h = Vec::new();
    for _ in 0..rng.below(5) {
        match rng.below(8) {
            0 => h.extend(input::bytes(rng, 12)),
            1 => h.extend_from_slice(b"no separator"),
            _ => {
                h.extend_from_slice(rng.pick(&[
                    b"Icy-Name".as_slice(),
                    b"icy-name",
                    b"ICY-GENRE",
                    b"icy-br",
                    b"",
                    b"Icy-\0Url",
                ]));
                h.extend_from_slice(rng.pick(&[b": ".as_slice(), b": ", b":", b":  ", b": : "]));
                h.extend(input::utf8ish(rng, 8));
            }
        }
        h.extend_from_slice(rng.pick(&[b"\n".as_slice(), b"\n", b"\r\n", b"", b"\n\n", b"\r"]));
    }
    h
}

#[test]
fn mp_parse_icy_metadata() {
    let envs = envs();
    run("mp_parse_icy_metadata", 202, N, |rng| {
        let (cp, env) = &envs[rng.below(envs.len())];
        let headers = icy_headers(rng);
        let packet = if rng.chance(4) {
            Vec::new()
        } else {
            icy_packet(rng)
        };
        let want = c::parse_icy_metadata(env, &headers, &packet);
        let got =
            network::mp_parse_icy_metadata(&mut RealHost, &env.r, &headers, &packet).map(tags_of);
        assert_eq!(want, got, "{cp:?} {headers:?} {packet:?}");
    });
}

/// `mp_tags_set_bstr` of `common/tags.c` through `mp_parse_icy_metadata`,
/// whose header loop is a sequence of such calls: many keys that differ in
/// case only.
#[test]
fn mp_tags_set_bstr() {
    let env = Env::new(b"auto");
    run("mp_tags_set_bstr", 203, N, |rng| {
        let mut headers = Vec::new();
        let mut got = tags::mp_tags_new();
        for _ in 0..rng.below(8) {
            let key = rng.pick(&[
                b"a".as_slice(),
                b"A",
                b"b",
                b"ab",
                b"AB",
                b"",
                b"a\0b",
                b"\xc3\xa4",
            ]);
            let value = input::text(rng, 6);
            if key.contains(&b'\n')
                || value.contains(&b'\n')
                || value.windows(2).any(|w| w == b": ")
            {
                continue;
            }
            headers.extend_from_slice(key);
            headers.extend_from_slice(b": ");
            headers.extend_from_slice(&value);
            headers.push(b'\n');
            // What the header loop passes on: the line without its line
            // break, split at the first ": ".
            let line = [key, b": ", &value].concat();
            let line =
                rmpv_misc::bstr::bstr_strip_linebreaks(&[line.as_slice(), b"\n"].concat()).to_vec();
            let (found, name, val) = rmpv_misc::bstr::bstr_split_tok(&line, b": ");
            if found {
                tags::mp_tags_set_bstr(&mut got, name, val);
            }
        }
        let want = c::parse_icy_metadata(&env, &headers, b"").unwrap_or_default();
        assert_eq!(want, (got.keys, got.values), "{headers:?}");
    });
}

#[test]
fn header_to_utf8() {
    let env = Env::new(b"auto");
    run("header_to_utf8", 204, N, |rng| {
        let text = if rng.chance(2) {
            input::utf8ish(rng, 12)
        } else {
            input::bytes(rng, 16)
        };
        let cp = if rng.chance(6) {
            input::text(rng, 6)
        } else {
            rng.pick(&CODEPAGES).to_vec()
        };
        let want = c::header_to_utf8(&env, &text, &cp);
        assert_eq!(
            want,
            network::header_to_utf8(&mut RealHost, &env.r, &text, &cp),
            "{text:?} {cp:?}"
        );
    });
}

/// The value of a `filename` or `filename*` parameter.
fn disposition_value(rng: &mut Rng) -> Vec<u8> {
    let mut v = Vec::new();
    if rng.chance(3) {
        v.extend_from_slice(rng.pick(&[
            b"UTF-8''".as_slice(),
            b"utf-8'en'",
            b"iso-8859-1''",
            b"+latin1'x'",
            b"''",
            b"'",
            b"auto'",
            b"UTF-8'''",
        ]));
    }
    for _ in 0..rng.below(6) {
        match rng.below(12) {
            0 => v.extend_from_slice(b"%e2%82%ac"),
            1 => v.extend_from_slice(rng.pick(&[
                b"%A3".as_slice(),
                b"%00",
                b"%2F",
                b"%5c",
                b"%",
                b"%4",
                b"%zz",
                b"%4g",
                b"%%41",
            ])),
            2 => v.extend_from_slice(rng.pick(&[b"/".as_slice(), b"\\", b"../", b"dir/", b"c:\\"])),
            3 => v.extend_from_slice(rng.pick(&[b" ".as_slice(), b"\t", b";", b"=", b"\"", b"'"])),
            4 => v.push(input::byte(rng)),
            5 => v.extend(input::utf8ish(rng, 3)),
            _ => v.extend_from_slice(rng.pick(&[
                b"file".as_slice(),
                b"name.mkv",
                b"a",
                b".txt",
                b"x y",
            ])),
        }
    }
    v
}

/// The value of a `Content-Disposition` header, or bytes like one.
fn disposition(rng: &mut Rng) -> Vec<u8> {
    if rng.chance(10) {
        let alphabet = b"=;\"' %/\\af*e\0\xe9";
        return (0..rng.below(24)).map(|_| rng.pick(alphabet)).collect();
    }
    let mut d = rng
        .pick(&[
            b"attachment".as_slice(),
            b"inline",
            b"",
            b"form-data",
            b"a=b",
        ])
        .to_vec();
    for _ in 0..rng.below(5) {
        d.extend_from_slice(rng.pick(&[b";".as_slice(), b"; ", b" ;", b";;", b""]));
        d.extend_from_slice(rng.pick(&[
            b"filename".as_slice(),
            b"filename",
            b"filename*",
            b"filename*",
            b"FileName",
            b"FILENAME*",
            b"name",
            b"filename**",
            b"file name",
            b"",
        ]));
        d.extend_from_slice(rng.pick(&[b"=".as_slice(), b"=", b" = ", b"", b"=="]));
        let value = disposition_value(rng);
        if rng.chance(2) {
            d.push(b'"');
            d.extend(value);
            d.extend_from_slice(rng.pick(&[b"\"".as_slice(), b"\"", b"\" ", b"\"x", b""]));
        } else {
            d.extend(value);
        }
    }
    d
}

#[test]
fn mp_parse_content_disposition() {
    let envs = envs();
    let mut named = 0;
    run("mp_parse_content_disposition", 205, N, |rng| {
        let (cp, env) = &envs[rng.below(envs.len())];
        let value = disposition(rng);
        let want = c::parse_content_disposition(env, &value);
        let got = network::mp_parse_content_disposition(&mut RealHost, &env.r, &value);
        assert_eq!(want, got, "{cp:?} {value:?}");
        named += usize::from(want.is_some());
    });
    // The generator must reach the code after the parameter loop.
    assert!(named > N / 4, "only {named} inputs gave a file name");
}
