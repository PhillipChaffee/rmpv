//! `common/playlist.c`. Each test makes the same playlists and entries on
//! both sides, calls one function, and compares its result and the state of
//! every object, freed ones included.

use std::ffi::{c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null, null_mut};

use rmpv_common::file_url;
use rmpv_common::global::MpvGlobal;
use rmpv_common::host::Host;
use rmpv_common::msg::MpLog;
use rmpv_common::playlist::{
    self as port, Cancel, Demuxer, DemuxerParams, EntryPtr, Playlist, PlaylistEntry, PlaylistParam,
    PlaylistPtr, Playlists,
};
use rmpv_common::real::RealHost;
use rmpv_common::real::msg::mp_msg;
use rmpv_common_difftest::log::{c_messages, port_messages};
use rmpv_common_difftest::{N, opt_cstr, run, show};
use rmpv_misc::cprintf::CArg;
use rmpv_misc_difftest::ffi::Bstr;
use rmpv_misc_difftest::host::TestHost;
use rmpv_misc_difftest::input::{self, Rng, cstring};
use rmpv_misc_difftest::{c, take_malloced};

/// Inputs per function: the two lists and their entries take some time to
/// make.
const WORLDS: usize = 20_000;

/// The pointer of an optional C string that has its NUL.
fn ptr(s: Option<&Vec<u8>>) -> *const c_char {
    s.map_or(null(), |s| s.as_ptr().cast())
}

/// The number of an entry as the C's dump writes it: -1 for NULL.
fn number(e: Option<EntryPtr>) -> i32 {
    e.map_or(-1, |e| e.id as i32)
}

/// Playlists and entries that are the same on both sides. An object has the
/// same number in `dt_world` of `shim/playlist_shim.c` and in the port's
/// table.
struct World {
    c: *mut c_void,
    r: Playlists,
}

impl Drop for World {
    fn drop(&mut self) {
        c!(dt_world_free(self.c));
    }
}

/// The number of entries of a list, often small.
const fn some_len(rng: &mut Rng) -> usize {
    match rng.below(80) {
        0 => 100 + rng.below(100),
        1..=8 => 8 + rng.below(30),
        _ => rng.below(8),
    }
}

/// A path of a playlist, which often starts with another one.
fn playlist_path(rng: &mut Rng) -> Vec<u8> {
    if rng.chance(20) {
        return input::text(rng, 6);
    }
    rng.pick(&[
        &b"/a"[..],
        b"/a/",
        b"/a//",
        b"/a/1.zip",
        b"/ab",
        b"/",
        b"",
        b"/a/x",
    ])
    .to_vec()
}

const fn flags(rng: &mut Rng) -> [bool; 4] {
    [rng.chance(2), rng.chance(2), rng.chance(2), rng.chance(2)]
}

fn bits(flags: [bool; 4]) -> c_int {
    (0..4).map(|n| c_int::from(flags[n]) << n).sum()
}

impl World {
    /// Two lists and two entries in none.
    fn new(rng: &mut Rng) -> Self {
        let mut w = Self {
            c: c!(dt_world_new()),
            r: port::playlists_new(),
        };
        for _ in 0..2 {
            let len = some_len(rng);
            w.add_list(rng, len);
        }
        w.add_entry(rng, None);
        w.add_entry(rng, None);
        w
    }

    /// A list with `len` entries and any other state that mpv can make.
    fn add_list(&mut self, rng: &mut Rng, len: usize) {
        let pl = PlaylistPtr {
            id: self.r.lists.len(),
        };
        let c_pl = c!(dt_playlist_new());
        c!(dt_world_add_list(self.c, c_pl));
        let [
            current_was_replaced,
            playlist_completed,
            playlist_started,
            _,
        ] = flags(rng);
        self.r.lists.push(Some(Playlist {
            entries: Vec::new(),
            current: None,
            current_was_replaced,
            playlist_completed,
            playlist_started,
            playlist_dir: rng.chance(2).then(|| input::text(rng, 4)),
            id_alloc: if rng.chance(30) {
                u64::MAX - rng.below(4) as u64
            } else {
                rng.below(1000) as u64
            },
        }));
        // Runs of entries with one path, as the playlists in a playlist make.
        let mut path = None;
        for _ in 0..len {
            if rng.chance(3) {
                path = (!rng.chance(4)).then(|| playlist_path(rng));
            }
            self.add_entry(rng, Some((pl, path.clone())));
        }
        let list = self.r.lists[pl.id].as_mut().unwrap();
        list.current = (!rng.chance(4) && len > 0).then(|| list.entries[rng.below(len)]);
        let dir = list.playlist_dir.as_ref().map(|s| cstring(s));
        c!(dt_world_set_list(
            c_pl,
            c!(dt_world_entry(self.c, number(list.current))),
            bits([
                current_was_replaced,
                playlist_completed,
                playlist_started,
                false
            ]),
            ptr(dir.as_ref()),
            list.id_alloc
        ));
    }

    /// An entry at the end of a list, with this path, or in no list.
    fn add_entry(&mut self, rng: &mut Rng, place: Option<(PlaylistPtr, Option<Vec<u8>>)>) {
        let pl = place.as_ref().map(|(pl, _)| *pl);
        let playlist_path = place.and_then(|(_, path)| path);
        let filename = match &playlist_path {
            Some(path) if rng.chance(4) => path.clone(),
            _ => input::text(rng, 5),
        };
        let [playlist_prev_attempt, init_failed, removed, reloading] = flags(rng);
        let e = EntryPtr {
            id: self.r.entries.len(),
        };
        let pl_index = pl.map_or(-1, |pl| {
            let entries = &mut self.r.lists[pl.id].as_mut().unwrap().entries;
            entries.push(e);
            entries.len() as i32 - 1
        });
        let entry = PlaylistEntry {
            pl,
            pl_index,
            id: rng.below(1000) as u64,
            filename: Some(filename),
            playlist_path,
            params: Vec::new(),
            title: rng.chance(3).then(|| input::text(rng, 4)),
            original_index: if rng.chance(2) {
                -1
            } else {
                rng.below(20) as i32
            },
            playlist_prev_attempt,
            init_failed,
            removed,
            reloading,
            reserved: if rng.chance(3) {
                rng.below(3) as i32
            } else {
                0
            },
            stream_flags: rng.below(5) as i32,
        };
        let strings = [&entry.filename, &entry.playlist_path, &entry.title]
            .map(|s| s.as_ref().map(|s| cstring(s)));
        c!(dt_world_raw_entry(
            self.c,
            self.c_list(pl.map_or(-1, |pl| pl.id as i32)),
            entry.pl_index,
            entry.id,
            ptr(strings[0].as_ref()),
            ptr(strings[1].as_ref()),
            ptr(strings[2].as_ref()),
            entry.original_index,
            entry.reserved,
            entry.stream_flags,
            bits([playlist_prev_attempt, init_failed, removed, reloading])
        ));
        self.r.entries.push(Some(entry));
    }

    fn c_list(&self, n: i32) -> *mut c_void {
        c!(dt_world_list(self.c, n))
    }

    /// The same list for both sides.
    fn list(&self, n: usize) -> (*mut c_void, PlaylistPtr) {
        (self.c_list(n as i32), PlaylistPtr { id: n })
    }

    /// The same entry for both sides.
    fn entry(&self, e: EntryPtr) -> (*mut c_void, EntryPtr) {
        (c!(dt_world_entry(self.c, e.id as i32)), e)
    }

    fn entry_or_null(&self, e: Option<EntryPtr>) -> *mut c_void {
        c!(dt_world_entry(self.c, number(e)))
    }

    fn entries(&self, list: usize) -> &[EntryPtr] {
        &self.r.lists[list].as_ref().unwrap().entries
    }

    /// An entry of the list, if it has one.
    fn some_entry(&self, rng: &mut Rng, list: usize) -> Option<EntryPtr> {
        let entries = self.entries(list);
        (!entries.is_empty()).then(|| entries[rng.below(entries.len())])
    }

    /// Any entry: one of a list, or one in none.
    const fn any_entry(&self, rng: &mut Rng) -> EntryPtr {
        EntryPtr {
            id: rng.below(self.r.entries.len()),
        }
    }

    /// Whether the C returned the entry that the port did.
    fn same_entry(&self, c_entry: *const c_void, r_entry: Option<EntryPtr>) {
        assert_eq!(
            c!(dt_world_entry_number(self.c, c_entry)),
            number(r_entry),
            "{}",
            show(&dump(&self.r))
        );
    }

    /// Whether every object is the same on both sides.
    fn same(&self) {
        let mut len = 0;
        let text = c!(dt_world_dump(self.c, &raw mut len));
        let want = take_malloced(text, len);
        let got = dump(&self.r);
        assert!(want == got, "C:\n{}\nport:\n{}", show(&want), show(&got));
    }
}

fn dump_string(out: &mut Vec<u8>, s: Option<&Vec<u8>>) {
    match s {
        Some(s) => {
            out.extend(format!(" {}:", s.len()).bytes());
            out.extend(s);
        }
        None => out.extend(b" NULL"),
    }
}

fn dump_entry(out: &mut Vec<u8>, e: &PlaylistEntry) {
    let text = format!(
        " pl={} i={} id={} o={} b={}{}{}{} r={} f={}",
        e.pl.map_or(-1, |pl| pl.id as i32),
        e.pl_index,
        e.id,
        e.original_index,
        i32::from(e.playlist_prev_attempt),
        i32::from(e.init_failed),
        i32::from(e.removed),
        i32::from(e.reloading),
        e.reserved,
        e.stream_flags
    );
    out.extend(text.bytes());
    dump_string(out, e.filename.as_ref());
    dump_string(out, e.playlist_path.as_ref());
    dump_string(out, e.title.as_ref());
    for p in &e.params {
        out.extend(format!(" {}:", p.name.len()).bytes());
        out.extend(&p.name);
        out.extend(format!("={}:", p.value.len()).bytes());
        out.extend(&p.value);
    }
}

/// The port's side of `dt_world_dump`.
fn dump(w: &Playlists) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, pl) in w.lists.iter().enumerate() {
        out.extend(format!("list {i}:").bytes());
        if let Some(pl) = pl {
            let text = format!(
                " cur={} b={}{}{} alloc={}",
                number(pl.current),
                i32::from(pl.current_was_replaced),
                i32::from(pl.playlist_completed),
                i32::from(pl.playlist_started),
                pl.id_alloc
            );
            out.extend(text.bytes());
            dump_string(&mut out, pl.playlist_dir.as_ref());
            for e in &pl.entries {
                out.extend(format!(" {}", e.id).bytes());
            }
        }
        out.push(b'\n');
    }
    for (n, e) in w.entries.iter().enumerate() {
        out.extend(format!("entry {n}:").bytes());
        if let Some(e) = e {
            dump_entry(&mut out, e);
        }
        out.push(b'\n');
    }
    out
}

/// Runs `case` on the first list of `count` worlds, then compares the state.
fn worlds(
    name: &str,
    seed: u64,
    count: usize,
    case: impl FnMut(&mut Rng, &mut World, *mut c_void, PlaylistPtr),
) {
    worlds_where(name, seed, count, |_| true, case);
}

/// As [`worlds`], on worlds for which `holds`.
fn worlds_where(
    name: &str,
    seed: u64,
    count: usize,
    holds: impl Fn(&World) -> bool,
    mut case: impl FnMut(&mut Rng, &mut World, *mut c_void, PlaylistPtr),
) {
    run(name, seed, count, |rng| {
        let mut w = World::new(rng);
        while !holds(&w) {
            w = World::new(rng);
        }
        let (c_pl, pl) = w.list(0);
        case(rng, &mut w, c_pl, pl);
        w.same();
    });
}

/// A file name, a URL or a path that `mp_normalize_path` changes.
fn filename(rng: &mut Rng) -> Vec<u8> {
    let rest = match rng.below(4) {
        0 => input::text(rng, 12),
        1 => b"/a/./b//c".to_vec(),
        2 => b"/usr/../usr/bin/x".to_vec(),
        _ => {
            let mut s = Vec::new();
            for _ in 0..rng.below(5) {
                s.extend(rng.pick(&[&b"%41"[..], b"%", b"%zz", b"%2", b"/", b"b", b"%2F", b"%00"]));
            }
            s
        }
    };
    let proto = rng.pick(&[
        &b""[..],
        b"",
        b"file://",
        b"file://",
        b"FILE://",
        b"file:/",
        b"http://",
        b"-",
    ]);
    [proto, &rest].concat()
}

#[test]
fn mp_file_url_to_filename() {
    run("mp_file_url_to_filename", 70, N, |rng| {
        let url = if rng.chance(3) {
            input::bytes(rng, 12)
        } else {
            filename(rng)
        };
        let c_name = c!(mp_file_url_to_filename(null_mut(), Bstr::of(&url)));
        assert_eq!(
            opt_cstr(c_name),
            file_url::mp_file_url_to_filename(&url),
            "{}",
            show(&url)
        );
        c!(ta_free(c_name.cast()));
    });
}

#[test]
fn playlist_entry_new() {
    worlds("playlist_entry_new", 71, WORLDS, |rng, w, _, _| {
        let file = cstring(&filename(rng));
        c!(dt_world_add_entry(
            w.c,
            c!(playlist_entry_new(file.as_ptr().cast()))
        ));
        port::playlist_entry_new(&mut TestHost::default(), &mut w.r, &file);
    });
    worlds("playlist_append_file", 72, WORLDS, |rng, w, c_pl, pl| {
        let file = cstring(&filename(rng));
        c!(playlist_append_file(c_pl, file.as_ptr().cast()));
        c!(dt_world_add_entry(w.c, c!(playlist_get_last(c_pl))));
        port::playlist_append_file(&mut TestHost::default(), &mut w.r, pl, &file);
    });
}

/// The same list of options for both sides.
fn params(rng: &mut Rng) -> Vec<PlaylistParam> {
    (0..rng.below(4))
        .map(|_| PlaylistParam {
            name: input::bytes(rng, 4),
            value: input::bytes(rng, 4),
        })
        .collect()
}

fn c_params(params: &[PlaylistParam]) -> Vec<[Bstr; 2]> {
    params
        .iter()
        .map(|p| [Bstr::of(&p.name), Bstr::of(&p.value)])
        .collect()
}

#[test]
fn playlist_params() {
    worlds("playlist_entry_add_param", 73, WORLDS, |rng, w, _, _| {
        let (c_e, e) = w.entry(w.any_entry(rng));
        for p in params(rng) {
            c!(playlist_entry_add_param(
                c_e,
                Bstr::of(&p.name),
                Bstr::of(&p.value)
            ));
            port::playlist_entry_add_param(&mut w.r, e, &p.name, &p.value);
        }
    });
    worlds("playlist_entry_add_params", 74, WORLDS, |rng, w, _, _| {
        for _ in 0..2 {
            let (c_e, e) = w.entry(w.any_entry(rng));
            let (r_params, count) = (params(rng), rng.below(4));
            let count = count.min(r_params.len());
            let c_params = c_params(&r_params);
            c!(playlist_entry_add_params(
                c_e,
                c_params.as_ptr(),
                count as c_int
            ));
            port::playlist_entry_add_params(&mut w.r, e, &r_params[..count]);
        }
    });
    worlds("playlist_set_params", 75, WORLDS, |rng, w, c_pl, pl| {
        // The second call drops what the first one set.
        for _ in 0..2 {
            let r_params = params(rng);
            let c_params = c_params(&r_params);
            c!(playlist_set_params(
                c_pl,
                c_params.as_ptr(),
                r_params.len() as c_int
            ));
            port::playlist_set_params(&mut w.r, pl, &r_params);
        }
    });
}

/// Shuffles the list on both sides with the same random numbers.
fn shuffle(rng: &mut Rng, w: &mut World, c_pl: *mut c_void, pl: PlaylistPtr) {
    let words = [(); 4].map(|()| rng.next_u64());
    c!(dt_fix_rand_seed(words.as_ptr()));
    c!(playlist_shuffle(c_pl));
    c!(dt_fix_rand_seed(null()));
    let mut host = TestHost {
        words: Some(words),
        ..TestHost::default()
    };
    port::playlist_shuffle(&mut host, &mut w.r, pl);
}

#[test]
fn playlist_update_indexes() {
    worlds("playlist_update_indexes", 76, WORLDS, |rng, w, _, pl| {
        // A list whose entries have indexes of other places.
        let len = w.entries(0).len();
        let mut entries = w.entries(0).to_vec();
        entries.rotate_left(rng.below(len + 1).min(len));
        let c_pl = w.c_list(0);
        c!(dt_world_set_entries(
            w.c,
            c_pl,
            entries
                .iter()
                .map(|e| e.id as c_int)
                .collect::<Vec<_>>()
                .as_ptr()
        ));
        w.r.lists[0].as_mut().unwrap().entries = entries;
        let mut place = || rng.below(len + 6) as i32 - 3;
        let (start, end) = (place(), place());
        c!(dt_playlist_update_indexes(c_pl, start, end));
        port::playlist_update_indexes(&mut w.r, pl, start, end);
    });
}

/// Whether the first list has an entry.
fn has_entries(w: &World) -> bool {
    !w.entries(0).is_empty()
}

#[test]
fn playlist_insert_and_move() {
    worlds("playlist_insert_at", 77, WORLDS, |rng, w, c_pl, pl| {
        let add = EntryPtr {
            id: w.r.entries.len() - 1,
        };
        let at = (!rng.chance(4)).then(|| w.some_entry(rng, 0)).flatten();
        c!(playlist_insert_at(
            c_pl,
            w.entry(add).0,
            w.entry_or_null(at)
        ));
        port::playlist_insert_at(&mut w.r, pl, add, at);
    });
    worlds_where(
        "playlist_move",
        78,
        WORLDS,
        has_entries,
        |rng, w, c_pl, pl| {
            let entry = w.some_entry(rng, 0).unwrap();
            let at = (!rng.chance(6)).then(|| w.some_entry(rng, 0)).flatten();
            c!(playlist_move(c_pl, w.entry(entry).0, w.entry_or_null(at)));
            port::playlist_move(&mut w.r, pl, entry, at);
        },
    );
}

#[test]
fn playlist_remove() {
    worlds_where(
        "playlist_remove",
        79,
        WORLDS,
        has_entries,
        |rng, w, c_pl, pl| {
            for _ in 0..w.entries(0).len().min(1 + rng.below(3)) {
                let entry = w.some_entry(rng, 0).unwrap();
                c!(playlist_remove(c_pl, w.entry(entry).0));
                port::playlist_remove(&mut w.r, pl, entry);
                w.same();
            }
        },
    );
    worlds("playlist_clear", 80, WORLDS, |_, w, c_pl, pl| {
        c!(playlist_clear(c_pl));
        port::playlist_clear(&mut w.r, pl);
    });
    worlds(
        "playlist_clear_except_current",
        81,
        WORLDS,
        |_, w, c_pl, pl| {
            c!(playlist_clear_except_current(c_pl));
            port::playlist_clear_except_current(&mut w.r, pl);
        },
    );
}

#[test]
fn playlist_entry_unref() {
    worlds("playlist_entry_unref", 82, WORLDS, |rng, w, _, _| {
        // The last reference to an entry in a playlist is the playlist's.
        let last = |w: &World, e: EntryPtr| {
            let entry = w.r.entries[e.id].as_ref().unwrap();
            entry.pl.is_some() && entry.reserved == 0
        };
        let mut e = w.any_entry(rng);
        while last(w, e) {
            e = w.any_entry(rng);
        }
        let (c_e, e) = w.entry(e);
        c!(playlist_entry_unref(c_e));
        port::playlist_entry_unref(&mut w.r, e);
    });
}

#[test]
fn playlist_set_on_all() {
    worlds(
        "playlist_populate_playlist_path",
        83,
        WORLDS,
        |rng, w, c_pl, pl| {
            let path = cstring(&playlist_path(rng));
            c!(playlist_populate_playlist_path(c_pl, path.as_ptr().cast()));
            port::playlist_populate_playlist_path(&mut w.r, pl, &path);
        },
    );
    worlds(
        "playlist_set_stream_flags",
        84,
        WORLDS,
        |rng, w, c_pl, pl| {
            let flags = rng.int();
            c!(playlist_set_stream_flags(c_pl, flags));
            port::playlist_set_stream_flags(&mut w.r, pl, flags);
        },
    );
    worlds("playlist_set_current", 85, WORLDS, |_, w, c_pl, pl| {
        c!(playlist_set_current(c_pl));
        port::playlist_set_current(&mut w.r, pl);
    });
}

#[test]
fn playlist_shuffle() {
    worlds("playlist_shuffle", 86, WORLDS, shuffle);
    run("cmp_unshuffle", 87, WORLDS, |rng| {
        let w = World::new(rng);
        let (c_a, a) = w.entry(w.any_entry(rng));
        let (c_b, b) = w.entry(w.any_entry(rng));
        assert_eq!(
            c!(dt_cmp_unshuffle(c_a, c_b)),
            port::cmp_unshuffle(&w.r, a, b)
        );
    });
    // Some entries have an original_index and some have none, so most of
    // these lists have no order.
    worlds("playlist_unshuffle", 88, WORLDS, |rng, w, c_pl, pl| {
        if rng.chance(3) {
            shuffle(rng, w, c_pl, pl);
            for _ in 0..rng.below(3) {
                w.add_entry(rng, Some((pl, None)));
            }
        }
        c!(playlist_unshuffle(c_pl));
        port::playlist_unshuffle(&mut w.r, pl);
    });
}

#[test]
fn playlist_places() {
    worlds("playlist_get_first", 89, WORLDS, |_, w, c_pl, pl| {
        w.same_entry(
            c!(playlist_get_first(c_pl)),
            port::playlist_get_first(&w.r, pl),
        );
    });
    worlds("playlist_get_last", 90, WORLDS, |_, w, c_pl, pl| {
        w.same_entry(
            c!(playlist_get_last(c_pl)),
            port::playlist_get_last(&w.r, pl),
        );
    });
    worlds("playlist_get_next", 91, WORLDS, |rng, w, c_pl, pl| {
        let direction = rng.pick(&[-1, 1]);
        w.same_entry(
            c!(playlist_get_next(c_pl, direction)),
            port::playlist_get_next(&w.r, pl, direction),
        );
    });
    worlds("playlist_entry_get_rel", 92, WORLDS, |rng, w, _, _| {
        let (c_e, e) = w.entry(w.any_entry(rng));
        let direction = rng.pick(&[-1, 1]);
        w.same_entry(
            c!(playlist_entry_get_rel(c_e, direction)),
            port::playlist_entry_get_rel(&w.r, e, direction),
        );
    });
    worlds("playlist_entry_to_index", 93, WORLDS, |rng, w, c_pl, pl| {
        let e = (!rng.chance(8)).then(|| w.any_entry(rng));
        assert_eq!(
            c!(playlist_entry_to_index(c_pl, w.entry_or_null(e))),
            port::playlist_entry_to_index(&w.r, pl, e)
        );
    });
    worlds("playlist_entry_count", 94, WORLDS, |_, w, c_pl, pl| {
        assert_eq!(
            c!(playlist_entry_count(c_pl)),
            port::playlist_entry_count(&w.r, pl)
        );
    });
    worlds(
        "playlist_entry_from_index",
        95,
        WORLDS,
        |rng, w, c_pl, pl| {
            let index = if rng.chance(2) {
                rng.int()
            } else {
                rng.below(w.entries(0).len() + 3) as i32 - 1
            };
            w.same_entry(
                c!(playlist_entry_from_index(c_pl, index)),
                port::playlist_entry_from_index(&w.r, pl, index),
            );
        },
    );
}

/// Whether `playlist_get_first_in_next_playlist` reads through a NULL
/// `current`, which crashes the C.
fn reads_null_current(w: &World, pl: PlaylistPtr, direction: i32) -> bool {
    let current = w.r.lists[pl.id].as_ref().unwrap().current;
    current.is_none()
        && port::playlist_get_next(&w.r, pl, direction).is_some_and(|e| {
            direction < 0 || w.r.entries[e.id].as_ref().unwrap().playlist_path.is_some()
        })
}

#[test]
fn playlist_get_first_in_playlist() {
    for (seed, direction) in [(96, 1), (102, -1)] {
        worlds_where(
            "playlist_get_first_in_next_playlist",
            seed,
            WORLDS,
            |w| !reads_null_current(w, PlaylistPtr { id: 0 }, direction),
            |_, w, c_pl, pl| {
                w.same_entry(
                    c!(playlist_get_first_in_next_playlist(c_pl, direction)),
                    port::playlist_get_first_in_next_playlist(&w.r, pl, direction),
                );
            },
        );
    }
    worlds(
        "playlist_get_first_in_same_playlist",
        97,
        WORLDS,
        |rng, w, _, _| {
            let e = (!rng.chance(8)).then(|| w.any_entry(rng));
            let path = (!rng.chance(8)).then(|| cstring(&playlist_path(rng)));
            w.same_entry(
                c!(playlist_get_first_in_same_playlist(
                    w.entry_or_null(e),
                    ptr(path.as_ref())
                )),
                port::playlist_get_first_in_same_playlist(&w.r, e, &path.unwrap_or_default()),
            );
        },
    );
}

#[test]
fn playlist_transfer() {
    worlds(
        "playlist_transfer_entries_to",
        98,
        WORLDS,
        |rng, w, c_pl, pl| {
            let (c_source, source) = w.list(1);
            let index = rng.below(w.entries(0).len() + 1) as i32;
            assert_eq!(
                c!(playlist_transfer_entries_to(c_pl, index, c_source)),
                port::playlist_transfer_entries_to(&mut w.r, pl, index, source)
            );
        },
    );
    // The C fails an assertion if `current` was replaced and is last.
    let has_room = |w: &World| {
        let list = w.r.lists[0].as_ref().unwrap();
        !list.current_was_replaced
            || list.current.is_none()
            || list.current != list.entries.last().copied()
    };
    worlds_where(
        "playlist_transfer_entries",
        99,
        WORLDS,
        has_room,
        |_, w, c_pl, pl| {
            let (c_source, source) = w.list(1);
            assert_eq!(
                c!(playlist_transfer_entries(c_pl, c_source)),
                port::playlist_transfer_entries(&mut w.r, pl, source)
            );
        },
    );
    worlds("playlist_append_entries", 100, WORLDS, |_, w, c_pl, pl| {
        let (c_source, source) = w.list(1);
        assert_eq!(
            c!(playlist_append_entries(c_pl, c_source)),
            port::playlist_append_entries(&mut w.r, pl, source)
        );
    });
}

/// The calls of `playlist_parse_file`, answered as the script of
/// `shim/playlist_shim.c` answers them, and noted among the messages as it
/// notes them.
struct ScriptHost {
    log: MpLog,
    demuxer: Option<Demuxer>,
}

fn event(text: &str) {
    mp_msg(
        MpLog { id: 0 },
        -1,
        b"%s",
        &[CArg::Str(Some(text.as_bytes()))],
    );
}

/// `s` in an [`event`], whose text has no byte outside ASCII.
fn lossy(s: &[u8]) -> &str {
    std::str::from_utf8(s).unwrap()
}

impl Host for ScriptHost {
    fn mp_msg(&mut self, log: MpLog, lev: i32, format: &[u8], args: &[CArg<'_>]) {
        mp_msg(log, lev, format, args);
    }

    fn av_strerror(&mut self, errnum: i32, errbuf: &mut [u8], errbuf_size: usize) -> i32 {
        RealHost.av_strerror(errnum, errbuf, errbuf_size)
    }

    fn global_log(&mut self, global: MpvGlobal) -> MpLog {
        MpLog { id: global.id }
    }

    fn mp_log_new(&mut self, parent: MpLog, name: &[u8]) -> MpLog {
        event(&format!("mp_log_new(1, {}, {})", parent.id, lossy(name)));
        self.log
    }

    fn mp_log_free(&mut self, log: MpLog) {
        event(&format!("talloc_free({})", i32::from(log == self.log)));
    }

    fn mp_get_user_path(&mut self, global: MpvGlobal, path: &[u8]) -> Vec<u8> {
        let path = lossy(path);
        event(&format!("mp_get_user_path({}, {path})", global.id));
        format!("user:{path}").into_bytes()
    }

    fn demux_open_url(
        &mut self,
        _w: &mut Playlists,
        url: &[u8],
        params: &DemuxerParams,
        cancel: Cancel,
        global: MpvGlobal,
    ) -> Option<Demuxer> {
        event(&format!(
            "demux_open_url({}, {}, {}, 0, {}, {})",
            lossy(url),
            lossy(&params.force_format),
            params.stream_flags,
            cancel.ptr.unwrap_or_default(),
            global.id
        ));
        self.demuxer.take()
    }

    fn demux_free(&mut self, w: &mut Playlists, demuxer: Demuxer) {
        let count = demuxer
            .playlist
            .map_or(-1, |pl| port::playlist_entry_count(w, pl));
        event(&format!("demux_free({count})"));
        RealHost.demux_free(w, demuxer);
    }
}

#[test]
fn playlist_parse_file() {
    worlds("playlist_parse_file", 101, WORLDS, |rng, w, c_pl, pl| {
        let kind = rng.below(4).min(2) as c_int;
        let filetype = (!rng.chance(3)).then(|| {
            let name = rng.pick(&[&b"hls"[..], b"hl", b"hlsx", b"", b"HLS"]);
            cstring(name)
        });
        let file = rng.pick(&["a.m3u", "~/list", "", "/x/%s.pls"]);
        let c_file = cstring(file.as_bytes());
        let cancel = (!rng.chance(4)).then(|| 1 + rng.below(1000) as u64);
        let global = MpvGlobal {
            id: rng.below(1000) as u64,
        };

        let mut c_ret = null_mut();
        let want = c_messages(|| {
            c!(dt_script_demuxer(kind, c_pl, ptr(filetype.as_ref())));
            c_ret = c!(dt_playlist_parse_file(
                c_file.as_ptr().cast(),
                std::ptr::without_provenance_mut(cancel.unwrap_or_default() as usize),
                std::ptr::without_provenance_mut(global.id as usize)
            ));
        });
        let log = c!(dt_script_end());
        if !c_ret.is_null() {
            c!(dt_world_add_list(w.c, c_ret));
        }

        let mut host = ScriptHost {
            log: MpLog {
                id: log.addr() as u64,
            },
            demuxer: (kind > 0).then(|| Demuxer {
                id: 0,
                playlist: (kind == 2).then_some(pl),
                filetype: filetype.clone(),
            }),
        };
        let mut ret = None;
        let got = port_messages(|| {
            let cancel = Cancel { ptr: cancel };
            ret = port::playlist_parse_file(&mut host, &mut w.r, file.as_bytes(), cancel, global);
        });
        assert_eq!(want, got, "{file}");
        assert_eq!(c_ret.is_null(), ret.is_none(), "{file}");
    });
}

/// Calls the function that `op` names in `dt_playlist_dies`, with any
/// arguments, and says whether it panicked.
fn panics(w: &mut Playlists, op: c_int, [a, b]: [Option<EntryPtr>; 2], n: i32) -> bool {
    let (pl, source) = (PlaylistPtr { id: 0 }, PlaylistPtr { id: 1 });
    let call = AssertUnwindSafe(|| match (op, a) {
        (0, Some(a)) => port::playlist_insert_at(w, pl, a, b),
        (1, Some(a)) => port::playlist_remove(w, pl, a),
        (2, Some(a)) => port::playlist_move(w, pl, a, b),
        (3, _) => _ = port::playlist_get_next(w, pl, n),
        (4, _) => _ = port::playlist_get_first_in_next_playlist(w, pl, n),
        (5, _) => _ = port::playlist_transfer_entries(w, pl, source),
        (6, _) => _ = port::playlist_transfer_entries_to(w, pl, n, source),
        (7, _) => port::playlist_clear(w, pl),
        (8, Some(a)) => port::playlist_entry_unref(w, a),
        (9, _) => _ = port::playlist_append_entries(w, source, source),
        _ => unreachable!("no such call"),
    });
    catch_unwind(call).is_err()
}

/// The port panics where the C fails an assertion or reads through a NULL
/// pointer, and nowhere else. The C runs in a process of its own.
#[test]
fn playlist_asserts() {
    let mut died = [0; 10];
    run("playlist.c where it aborts", 103, WORLDS / 10, |rng| {
        let mut w = World::new(rng);
        // `current` may be an entry of the other list, or of none.
        if rng.chance(3) {
            let current = w.any_entry(rng);
            c!(dt_world_set_current(w.c_list(0), w.entry(current).0));
            w.r.lists[0].as_mut().unwrap().current = Some(current);
        }
        let op = rng.below(10) as c_int;
        // An entry that is added twice is in two places, which no caller does.
        let a = if op == 0 {
            EntryPtr {
                id: w.r.entries.len() - 1,
            }
        } else {
            w.any_entry(rng)
        };
        let b = (!rng.chance(4)).then(|| w.any_entry(rng));
        let n = rng.pick(&[-1, 1, -1, 1, 0, 2]);
        let aborts = c!(dt_playlist_dies(
            op,
            w.c_list(0),
            w.c_list(1),
            w.entry(a).0,
            w.entry_or_null(b),
            n
        ));
        let state = show(&dump(&w.r));
        assert_eq!(
            aborts,
            panics(&mut w.r, op, [Some(a), b], n),
            "{op} {a:?} {b:?} {n} {state}"
        );
        died[op as usize] += i32::from(aborts);
    });
    assert!(died.iter().all(|&n| n > 0), "{died:?}");
}
