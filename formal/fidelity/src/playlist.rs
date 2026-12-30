//! Generates random operation scripts for the playlist target.

use crate::rng::Rng;

/// Filenames for `playlist_entry_new`, each with the filename mpv stores for it.
/// Relative paths and `..` are left out: their result depends on the working
/// directory and the filesystem.
const FILES: [(&str, &str); 12] = [
    ("/a", "/a"),
    ("/b", "/b"),
    ("/./a", "/a"),
    ("/a//b/./c/", "/a/b/c"),
    ("//", "/"),
    ("-", "-"),
    ("http://h/x", "http://h/x"),
    ("file:///b", "/b"),
    ("file:///a%20b", "/a b"),
    ("FILE:///a/./b//c", "/a/b/c"),
    ("file://%2Fa", "/a"),
    ("file:///a%zzb%4", "/a%zzb%4"),
];

/// Playlist paths; most equal a stored filename so `playlist_set_current` matches.
/// Some are a prefix of another, with and without a trailing separator, for
/// `playlist_get_first_in_same_playlist`.
const PATHS: [&str; 8] = [
    "/a",
    "/b",
    "/a/b/c",
    "/",
    "http://h/x",
    "/other",
    "/a/",
    "/a/b",
];

/// Playlist files for `playlist_parse_file`. `mp_get_user_path` expands the second.
const PLAYLIST_FILES: [&str; 2] = ["/lists/one", "~/two"];

/// Most playlists stay shorter than this so boundaries are hit often.
const SHORT: i64 = 6;
/// Transfers may grow a playlist up to this.
const LONGEST: i64 = 9;

#[derive(Debug)]
struct Entry {
    token: u64,
    filename: &'static str,
    playlist_path: Option<&'static str>,
    /// C `original_index`: `-1` until the playlist is shuffled.
    original_index: i64,
}

/// The entry the harness holds a reference on.
#[derive(Debug)]
struct Held {
    token: u64,
    reserved: i64,
    listed: bool,
}

/// C `playlist_completed` and `playlist_started`, which a transfer copies.
#[derive(Clone, Copy, Debug, Default)]
struct Progress {
    completed: bool,
    started: bool,
}

/// What the generator must know about the playlist to stay within the C
/// functions' preconditions.
#[derive(Debug, Default)]
struct Shadow {
    entries: Vec<Entry>,
    current: Option<u64>,
    current_was_replaced: bool,
    progress: Progress,
    has_dir: bool,
    held: Option<Held>,
    tokens: u64,
    /// The second playlist, which the transfer functions empty into the first.
    source: Vec<Entry>,
    source_progress: Progress,
}

/// `playlist_shuffle` with the harness's replacement for `mp_rand_in_range32`.
fn shuffle(entries: &mut [Entry], numbers: &[i64]) {
    for (index, entry) in entries.iter_mut().enumerate() {
        entry.original_index = i64::try_from(index).unwrap_or(0);
    }
    let len = entries.len();
    for (index, number) in numbers.iter().enumerate().take(len.saturating_sub(1)) {
        let pick = index + usize::try_from(*number).unwrap_or(0) % (len - index);
        entries.swap(index, pick);
    }
}

/// One number per call `playlist_shuffle` makes to `mp_rand_in_range32`.
fn shuffle_numbers(rng: &mut Rng, len: usize) -> (Vec<i64>, String) {
    let numbers: Vec<i64> = (1..len).map(|_| rng.range(0, 99)).collect();
    let words: Vec<String> = numbers.iter().map(|number| format!(" {number}")).collect();
    let text = format!("{}{}", numbers.len(), words.concat());
    (numbers, text)
}

impl Shadow {
    fn len(&self) -> i64 {
        i64::try_from(self.entries.len()).unwrap_or(0)
    }

    fn token_at(&self, index: i64) -> Option<u64> {
        let index = usize::try_from(index).ok()?;
        self.entries.get(index).map(|entry| entry.token)
    }

    fn source_len(&self) -> i64 {
        i64::try_from(self.source.len()).unwrap_or(0)
    }

    const fn new_entry(&mut self, filename: &'static str) -> Entry {
        self.tokens += 1;
        Entry {
            token: self.tokens,
            filename,
            playlist_path: None,
            original_index: -1,
        }
    }

    fn insert(&mut self, at: i64, filename: &'static str) {
        let entry = self.new_entry(filename);
        let index = usize::try_from(at).unwrap_or(self.entries.len());
        self.entries.insert(index.min(self.entries.len()), entry);
    }

    fn source_insert(&mut self, at: i64, filename: &'static str) {
        let entry = self.new_entry(filename);
        let index = usize::try_from(at).unwrap_or(self.source.len());
        self.source.insert(index.min(self.source.len()), entry);
    }

    fn current_index(&self) -> Option<usize> {
        let current = self.current?;
        self.entries.iter().position(|entry| entry.token == current)
    }

    /// libc defines `qsort` only for a consistent order. `cmp_unshuffle` is one
    /// exactly when no entry with an unknown original index follows one with a
    /// known index.
    fn can_unshuffle(&self) -> bool {
        self.entries
            .iter()
            .skip_while(|entry| entry.original_index < 0)
            .all(|entry| entry.original_index >= 0)
    }

    /// `playlist_get_first_in_next_playlist` reads `pl->current->playlist_path`
    /// without checking `pl->current`. This is false when that would crash.
    fn can_next_playlist(&self, direction: i64) -> bool {
        if self.current.is_some() || self.entries.is_empty() {
            return true;
        }
        if self.progress.completed && direction < 0 {
            return false;
        }
        if !self.progress.started && direction > 0 {
            return self
                .entries
                .first()
                .is_some_and(|entry| entry.playlist_path.is_none());
        }
        true
    }

    /// Where `playlist_transfer_entries` inserts, when its assertions hold.
    fn transfer_index(&self) -> Option<usize> {
        let Some(current) = self.current_index() else {
            return Some(self.entries.len());
        };
        let index = current + 1 + usize::from(self.current_was_replaced);
        (index <= self.entries.len()).then_some(index)
    }

    fn drop_source(&mut self) {
        self.source.clear();
        self.source_progress = Progress::default();
    }

    fn transfer(&mut self, at: usize) {
        let moved = std::mem::take(&mut self.source);
        let at = at.min(self.entries.len());
        self.entries.splice(at..at, moved);
        self.progress = self.source_progress;
        self.drop_source();
    }

    fn remove(&mut self, index: usize) {
        if index >= self.entries.len() {
            return;
        }
        let entry = self.entries.remove(index);
        if self.current == Some(entry.token) {
            self.current = self.entries.get(index).map(|next| next.token);
            self.current_was_replaced = true;
        }
        if let Some(held) = self.held.as_mut()
            && held.token == entry.token
        {
            held.listed = false;
            held.reserved -= 1;
        }
    }

    fn clear(&mut self, keep_current: bool) {
        for index in (0..self.entries.len()).rev() {
            let token = self.entries.get(index).map(|entry| entry.token);
            if !(keep_current && token == self.current) {
                self.remove(index);
            }
        }
        self.progress = Progress::default();
        if !keep_current {
            self.current_was_replaced = false;
            self.has_dir = false;
        }
    }

    fn move_entry(&mut self, from: i64, at: i64) {
        let (Ok(from), len) = (usize::try_from(from), self.entries.len()) else {
            return;
        };
        let index = usize::try_from(at).unwrap_or(len);
        if from == index || from >= len {
            return;
        }
        let entry = self.entries.remove(from);
        let target = if from < index { index - 1 } else { index };
        self.entries.insert(target, entry);
    }

    fn set_current(&mut self) {
        if !self.has_dir {
            return;
        }
        let found = self
            .entries
            .iter()
            .find(|entry| entry.playlist_path == Some(entry.filename));
        if let Some(entry) = found {
            self.current = Some(entry.token);
        }
    }

    /// `playlist_entry_unref` may run when it frees nothing or the entry is detached.
    fn can_unref(&self) -> bool {
        self.held
            .as_ref()
            .is_some_and(|held| held.reserved >= 1 || !held.listed)
    }

    const fn unref(&mut self) {
        let Some(held) = self.held.as_mut() else {
            return;
        };
        held.reserved -= 1;
        // Freed, or owned by the playlist alone again.
        if held.reserved < 0 || (held.listed && held.reserved == 0) {
            self.held = None;
        }
    }
}

/// A count and that many name and value words.
fn params(rng: &mut Rng) -> String {
    let count = rng.range(0, 3);
    let pairs: Vec<String> = (0..count)
        .map(|_| format!(" n{} v{}", rng.range(0, 2), rng.range(0, 2)))
        .collect();
    format!("{count}{}", pairs.concat())
}

/// One script line per operation. Every operation respects the C function's
/// asserted preconditions, so the real code never hits undefined behaviour.
pub(crate) fn script(rng: &mut Rng, sequences: usize, operations: usize) -> String {
    let mut out = String::new();
    for _ in 0..sequences {
        out.push_str("reset\n");
        let mut shadow = Shadow::default();
        for _ in 0..operations {
            out.push_str(&operation(rng, &mut shadow));
            out.push('\n');
        }
    }
    out
}

/// What [`operation`] drew before the operation number, and the playlist's
/// length then.
#[derive(Clone, Copy, Debug)]
struct Op {
    n: i64,
    file: &'static str,
    stored: &'static str,
    len: i64,
    last: i64,
}

/// One script line. The number drawn picks the operation; where its guard
/// fails the operation is `next`, as for numbers no operation has.
fn operation(rng: &mut Rng, shadow: &mut Shadow) -> String {
    let len = shadow.len();
    let (file, stored) = rng.pick(&FILES).unwrap_or(("/a", "/a"));
    let op = Op {
        n: rng.range(0, 48),
        file,
        stored,
        len,
        last: len - 1,
    };
    let line = match op.n {
        0..=12 => edit(rng, shadow, op),
        13..=22 => state(rng, shadow, op),
        23..=31 => lookup(rng, shadow, op),
        32..=39 => order(rng, shadow, op),
        _ => source(rng, shadow, op),
    };
    line.unwrap_or_else(|| format!("next {}", rng.direction()))
}

/// The operations numbered 0 to 12: inserts, appends, removes, clears and moves entries. `None` where
/// the number's guard fails, for the fallback.
fn edit(rng: &mut Rng, shadow: &mut Shadow, op: Op) -> Option<String> {
    let Op {
        n,
        file,
        stored,
        len,
        last,
        ..
    } = op;
    Some(match n {
        0..=3 if len < SHORT => {
            let at = rng.range(-1, last);
            shadow.insert(at, stored);
            format!("insert {at} {file}")
        }
        4 | 5 if len < SHORT => {
            shadow.insert(-1, stored);
            format!("append {file}")
        }
        6 | 7 if len > 0 => {
            let index = rng.range(0, last);
            shadow.remove(usize::try_from(index).unwrap_or(0));
            format!("remove {index}")
        }
        8 if rng.next().is_multiple_of(2) => {
            shadow.clear(false);
            "clear".to_owned()
        }
        9 if rng.next().is_multiple_of(2) => {
            shadow.clear(true);
            "clearx".to_owned()
        }
        10..=12 if len > 0 => {
            let (from, at) = (rng.range(0, last), rng.range(-1, last));
            shadow.move_entry(from, at);
            format!("move {from} {at}")
        }
        _ => return None,
    })
}

/// The operations numbered 13 to 22: sets the current entry, flags, directory and parameters. `None` where
/// the number's guard fails, for the fallback.
fn state(rng: &mut Rng, shadow: &mut Shadow, op: Op) -> Option<String> {
    let Op { n, len, last, .. } = op;
    Some(match n {
        13 => {
            let index = rng.range(-1, last);
            shadow.current = shadow.token_at(index);
            format!("setcur {index}")
        }
        14 => {
            shadow.current_was_replaced = rng.next().is_multiple_of(2);
            shadow.progress = Progress {
                completed: rng.next().is_multiple_of(2),
                started: rng.next().is_multiple_of(2),
            };
            format!(
                "flags {} {} {}",
                i32::from(shadow.current_was_replaced),
                i32::from(shadow.progress.completed),
                i32::from(shadow.progress.started)
            )
        }
        15 => {
            shadow.has_dir = rng.next().is_multiple_of(2);
            format!("setdir {}", i32::from(shadow.has_dir))
        }
        16 => {
            let path = rng.pick(&PATHS).unwrap_or("/a");
            for entry in &mut shadow.entries {
                entry.playlist_path = Some(path);
            }
            format!("populate {path}")
        }
        17 => format!("streamflags {}", rng.range(0, 31)),
        18 if len > 0 => format!(
            "addparam {} n{} v{}",
            rng.range(0, last),
            rng.range(0, 2),
            rng.range(0, 2)
        ),
        19 if len > 0 => format!("addparams {} {}", rng.range(0, last), params(rng)),
        20 => format!("setparams {}", params(rng)),
        21 | 22 => {
            shadow.set_current();
            "setcurrent".to_owned()
        }
        _ => return None,
    })
}

/// The operations numbered 23 to 31: references on the held entry, and index and relative lookups. `None` where
/// the number's guard fails, for the fallback.
fn lookup(rng: &mut Rng, shadow: &mut Shadow, op: Op) -> Option<String> {
    let Op {
        n, file, len, last, ..
    } = op;
    Some(match n {
        23 if len > 0 && shadow.held.is_none() => {
            let index = rng.range(0, last);
            shadow.held = shadow.token_at(index).map(|token| Held {
                token,
                reserved: 1,
                listed: true,
            });
            format!("hold {index}")
        }
        23 | 24 if shadow.held.as_ref().is_some_and(|held| held.reserved < 2) => {
            if let Some(held) = shadow.held.as_mut() {
                held.reserved += 1;
            }
            "ref".to_owned()
        }
        24 | 25 if shadow.can_unref() => {
            shadow.unref();
            "unref".to_owned()
        }
        26 => format!("new {file}"),
        27 => "count".to_owned(),
        28 => format!("fromidx {}", rng.range(-2, len + 1)),
        29 if shadow.held.is_some() && rng.next().is_multiple_of(2) => "toidx -3".to_owned(),
        29 => format!("toidx {}", rng.range(-2, last)),
        30 if rng.next().is_multiple_of(2) => "first".to_owned(),
        30 => "last".to_owned(),
        31 if rng.next().is_multiple_of(2) => {
            let entry = if shadow.held.is_some() && rng.next().is_multiple_of(4) {
                -3
            } else if len == 0 || rng.next().is_multiple_of(8) {
                -2
            } else {
                rng.range(0, last)
            };
            format!("rel {entry} {}", rng.direction())
        }
        31 => format!(
            "reindex {} {} {} {}",
            rng.range(-1, last),
            rng.range(-3, len + 3),
            rng.range(-3, len + 3),
            rng.range(-3, len + 3)
        ),
        _ => return None,
    })
}

/// The operations numbered 32 to 39: shuffles, comparisons and walks to the next playlist. `None` where
/// the number's guard fails, for the fallback.
fn order(rng: &mut Rng, shadow: &mut Shadow, op: Op) -> Option<String> {
    let Op { n, len, last, .. } = op;
    Some(match n {
        32 | 33 => {
            let (numbers, text) = shuffle_numbers(rng, shadow.entries.len());
            shuffle(&mut shadow.entries, &numbers);
            format!("shuffle {text}")
        }
        34 | 35 if shadow.can_unshuffle() => {
            // Stable, so entries with equal original indexes keep their order.
            shadow.entries.sort_by_key(|entry| entry.original_index);
            "unshuffle".to_owned()
        }
        36 if len > 0 => format!("cmp {} {}", rng.range(0, last), rng.range(0, last)),
        37 | 38 => {
            let direction = rng.direction();
            if shadow.can_next_playlist(direction) {
                format!("nextpl {direction}")
            } else {
                format!("next {direction}")
            }
        }
        39 => {
            let entry = if shadow.held.is_some() && rng.next().is_multiple_of(8) {
                -3
            } else {
                rng.range(-2, last)
            };
            let path = if rng.next().is_multiple_of(8) {
                "~"
            } else {
                rng.pick(&PATHS).unwrap_or("/a")
            };
            format!("samepl {entry} {path}")
        }
        _ => return None,
    })
}

/// The operations numbered 40 to 48: the second playlist, transfers into the first, and playlist parsing. `None` where
/// the number's guard fails, for the fallback.
fn source(rng: &mut Rng, shadow: &mut Shadow, op: Op) -> Option<String> {
    let Op {
        n,
        file,
        stored,
        len,
        ..
    } = op;
    Some(match n {
        40 | 41 if shadow.source_len() < 4 => {
            let at = rng.range(-1, shadow.source_len() - 1);
            shadow.source_insert(at, stored);
            format!("srcinsert {at} {file}")
        }
        42 => {
            let path = rng.pick(&PATHS).unwrap_or("/a");
            for entry in &mut shadow.source {
                entry.playlist_path = Some(path);
            }
            format!("srcpopulate {path}")
        }
        43 if rng.next().is_multiple_of(2) => {
            shadow.source_progress = Progress {
                completed: rng.next().is_multiple_of(2),
                started: rng.next().is_multiple_of(2),
            };
            format!(
                "srcflags {} {}",
                i32::from(shadow.source_progress.completed),
                i32::from(shadow.source_progress.started)
            )
        }
        43 => format!("srcsetcur {}", rng.range(-1, shadow.source_len() - 1)),
        44 if rng.next().is_multiple_of(2) => {
            let (numbers, text) = shuffle_numbers(rng, shadow.source.len());
            shuffle(&mut shadow.source, &numbers);
            format!("srcshuffle {text}")
        }
        44 | 45 if len + shadow.source_len() <= LONGEST => {
            let at = rng.range(0, len);
            shadow.transfer(usize::try_from(at).unwrap_or(0));
            format!("transferto {at}")
        }
        46 if len + shadow.source_len() <= LONGEST && shadow.transfer_index().is_some() => {
            let at = shadow.transfer_index().unwrap_or(0);
            shadow.transfer(at);
            "transfer".to_owned()
        }
        47 if len + shadow.source_len() <= LONGEST => {
            shadow.transfer(shadow.entries.len());
            "appendentries".to_owned()
        }
        48 => {
            let file = rng.pick(&PLAYLIST_FILES).unwrap_or("/lists/one");
            let kind = rng.range(0, 2);
            let filetype = rng.pick(&["~", "hls", "m3u"]).unwrap_or("~");
            if kind == 2 {
                shadow.drop_source();
            }
            format!("parse {file} {kind} {filetype}")
        }
        _ => return None,
    })
}

#[cfg(test)]
#[expect(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    reason = "a test that meets a surprise should fail there"
)]
mod tests {
    use super::*;
    use crate::grammar;

    /// The playlist harness's operations and their fields.
    const GRAMMAR: [(&str, &str); 42] = [
        ("reset", ""),
        ("insert", "i w"),
        ("append", "w"),
        ("remove", "i"),
        ("clear", ""),
        ("clearx", ""),
        ("move", "i i"),
        ("setcur", "i"),
        ("flags", "b b b"),
        ("setdir", "b"),
        ("populate", "w"),
        ("streamflags", "i"),
        ("addparam", "i w w"),
        ("addparams", "i #ww"),
        ("setparams", "#ww"),
        ("setcurrent", ""),
        ("hold", "i"),
        ("ref", ""),
        ("unref", ""),
        ("new", "w"),
        ("count", ""),
        ("fromidx", "i"),
        ("toidx", "i"),
        ("first", ""),
        ("last", ""),
        ("rel", "i i"),
        ("reindex", "i i i i"),
        ("shuffle", "#i"),
        ("unshuffle", ""),
        ("cmp", "i i"),
        ("nextpl", "i"),
        ("next", "i"),
        ("samepl", "i w"),
        ("srcinsert", "i w"),
        ("srcpopulate", "w"),
        ("srcflags", "b b"),
        ("srcsetcur", "i"),
        ("srcshuffle", "#i"),
        ("transferto", "i"),
        ("transfer", ""),
        ("appendentries", ""),
        ("parse", "w i w"),
    ];

    fn shadow_with(filenames: &[&'static str]) -> Shadow {
        let mut shadow = Shadow::default();
        for filename in filenames {
            shadow.insert(-1, filename);
        }
        shadow
    }

    fn tokens(entries: &[Entry]) -> Vec<u64> {
        entries.iter().map(|entry| entry.token).collect()
    }

    #[test]
    fn a_script_is_one_line_per_operation_and_uses_every_one() {
        let text = script(&mut Rng(1), 300, 40);
        assert_eq!(text.lines().count(), 300 * 41);
        assert_eq!(text.lines().filter(|line| *line == "reset").count(), 300);
        assert_eq!(grammar::check(&text, &GRAMMAR), grammar::names(&GRAMMAR));
        assert_eq!(text, script(&mut Rng(1), 300, 40));
        assert_ne!(text, script(&mut Rng(2), 300, 40));
    }

    /// The generator keeps the playlists within the sizes the harness holds
    /// and the held entry's reference count within what the C allows.
    #[test]
    fn operations_keep_the_shadow_within_its_bounds() {
        let mut rng = Rng(5);
        for _ in 0..200 {
            let mut shadow = Shadow::default();
            for _ in 0..60 {
                let line = operation(&mut rng, &mut shadow);
                assert!(shadow.len() <= LONGEST, "{line}");
                assert!(shadow.source_len() <= 4, "{line}");
                if let Some(held) = &shadow.held {
                    assert!((0..=2).contains(&held.reserved), "{line}");
                }
                if let Some(current) = shadow.current {
                    assert!(
                        shadow.entries.iter().any(|entry| entry.token == current),
                        "{line}"
                    );
                }
            }
        }
    }

    #[test]
    fn insert_clamps_to_the_ends() {
        let mut shadow = shadow_with(&["/a", "/b"]);
        shadow.insert(0, "/c");
        shadow.insert(99, "/d");
        shadow.insert(-1, "/e");
        let names: Vec<&str> = shadow.entries.iter().map(|entry| entry.filename).collect();
        assert_eq!(names, ["/c", "/a", "/b", "/d", "/e"]);
        assert_eq!(shadow.token_at(1), Some(1));
        assert_eq!(shadow.token_at(-1), None);
        assert_eq!(shadow.token_at(5), None);
    }

    #[test]
    fn removing_the_current_entry_moves_current_to_the_next() {
        let mut shadow = shadow_with(&["/a", "/b", "/c"]);
        shadow.current = Some(2);
        shadow.held = Some(Held {
            token: 2,
            reserved: 1,
            listed: true,
        });
        shadow.remove(1);
        assert_eq!(shadow.current, Some(3));
        assert!(shadow.current_was_replaced);
        let held = shadow.held.as_ref().unwrap();
        assert_eq!((held.listed, held.reserved), (false, 0));
        shadow.remove(1);
        assert_eq!(shadow.current, None);
        // Out of range: nothing happens.
        shadow.remove(5);
        assert_eq!(tokens(&shadow.entries), [1]);
    }

    #[test]
    fn clear_keeps_the_current_entry_only_when_asked() {
        let mut shadow = shadow_with(&["/a", "/b", "/c"]);
        shadow.current = Some(2);
        shadow.has_dir = true;
        shadow.progress.started = true;
        shadow.clear(true);
        assert_eq!(tokens(&shadow.entries), [2]);
        assert!(shadow.has_dir);
        assert!(!shadow.progress.started);
        shadow.clear(false);
        assert!(shadow.entries.is_empty());
        assert!(!shadow.has_dir && !shadow.current_was_replaced);
    }

    #[test]
    fn move_entry_inserts_before_the_target_index() {
        let mut shadow = shadow_with(&["/a", "/b", "/c", "/d"]);
        shadow.move_entry(0, 2);
        assert_eq!(tokens(&shadow.entries), [2, 1, 3, 4]);
        shadow.move_entry(3, 0);
        assert_eq!(tokens(&shadow.entries), [4, 2, 1, 3]);
        shadow.move_entry(1, -1);
        assert_eq!(tokens(&shadow.entries), [4, 1, 3, 2]);
        for (from, at) in [(2, 2), (9, 0), (-1, 0)] {
            shadow.move_entry(from, at);
            assert_eq!(tokens(&shadow.entries), [4, 1, 3, 2]);
        }
    }

    #[test]
    fn shuffle_records_original_indexes_and_unshuffle_needs_them_in_order() {
        let mut shadow = shadow_with(&["/a", "/b", "/c"]);
        assert!(shadow.can_unshuffle());
        shuffle(&mut shadow.entries, &[2, 0]);
        assert_eq!(tokens(&shadow.entries), [3, 2, 1]);
        let indexes: Vec<i64> = shadow.entries.iter().map(|e| e.original_index).collect();
        assert_eq!(indexes, [2, 1, 0]);
        shadow.insert(0, "/d");
        assert!(shadow.can_unshuffle());
        shadow.insert(-1, "/e");
        assert!(!shadow.can_unshuffle());

        let (numbers, text) = shuffle_numbers(&mut Rng(1), 4);
        assert_eq!(numbers.len(), 3);
        assert!(numbers.iter().all(|n| (0..=99).contains(n)));
        assert!(text.starts_with("3 "));
    }

    #[test]
    fn the_next_playlist_is_asked_for_only_where_the_c_reads_a_current_entry_safely() {
        let mut shadow = Shadow::default();
        assert!(shadow.can_next_playlist(1));
        shadow.insert(-1, "/a");
        shadow.progress.completed = true;
        assert!(!shadow.can_next_playlist(-1));
        // Not started: the C reads the first entry's playlist path.
        assert!(shadow.can_next_playlist(1));
        shadow.entries[0].playlist_path = Some("/a");
        assert!(!shadow.can_next_playlist(1));
        shadow.progress.started = true;
        assert!(shadow.can_next_playlist(1));
        shadow.current = Some(1);
        assert!(shadow.can_next_playlist(-1));
    }

    #[test]
    fn transfers_insert_after_the_current_entry_and_take_the_source_progress() {
        let mut shadow = shadow_with(&["/a", "/b"]);
        assert_eq!(shadow.transfer_index(), Some(2));
        shadow.current = Some(1);
        assert_eq!(shadow.transfer_index(), Some(1));
        shadow.current_was_replaced = true;
        assert_eq!(shadow.transfer_index(), Some(2));
        shadow.current = Some(2);
        assert_eq!(shadow.transfer_index(), None);

        shadow.source_insert(-1, "/x");
        shadow.source_insert(0, "/y");
        shadow.source_progress.completed = true;
        shadow.transfer(1);
        assert_eq!(tokens(&shadow.entries), [1, 4, 3, 2]);
        assert!(shadow.progress.completed);
        assert!(shadow.source.is_empty());
        assert!(!shadow.source_progress.completed);
    }

    #[test]
    fn set_current_picks_the_entry_whose_path_is_its_filename() {
        let mut shadow = shadow_with(&["/a", "/b"]);
        shadow.entries[1].playlist_path = Some("/b");
        shadow.set_current();
        assert_eq!(shadow.current, None);
        shadow.has_dir = true;
        shadow.set_current();
        assert_eq!(shadow.current, Some(2));
    }

    #[test]
    fn unref_frees_or_returns_the_entry_to_the_playlist() {
        let mut shadow = Shadow::default();
        assert!(!shadow.can_unref());
        shadow.unref();
        shadow.held = Some(Held {
            token: 1,
            reserved: 2,
            listed: true,
        });
        assert!(shadow.can_unref());
        shadow.unref();
        assert!(shadow.held.is_some());
        shadow.unref();
        assert!(shadow.held.is_none());
        shadow.held = Some(Held {
            token: 1,
            reserved: 0,
            listed: false,
        });
        assert!(shadow.can_unref());
        shadow.unref();
        assert!(shadow.held.is_none());
    }

    #[test]
    fn params_are_a_count_and_that_many_pairs() {
        let mut rng = Rng(3);
        for _ in 0..50 {
            let text = params(&mut rng);
            let words: Vec<&str> = text.split(' ').collect();
            let count: usize = words[0].parse().unwrap();
            assert!(count <= 3);
            assert_eq!(words.len(), 1 + 2 * count);
        }
    }
}
