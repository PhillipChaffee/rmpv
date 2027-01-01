//! Port of mpv's `common/playlist.c`: the list of files to play.
//!
//! In C, entries and playlists point to each other. `playlist_entry_get_rel`
//! and `playlist_entry_unref` reach the playlist only through the entry. A
//! removed entry lives on while it is `reserved`. After
//! `playlist_transfer_entries`, `current` of the emptied playlist points to
//! an entry of the other one. So both kinds of object are in a table,
//! [`Playlists`], and a pointer is the number of an object in it. Every
//! function takes the table before the parameters of the C function.
//!
//! An object that was freed leaves an empty place, whose number is not used
//! again. A function that reaches one panics, where the C reads freed
//! memory.

use rmpv_misc::bstr::{bstr_startswith, bstr0, bstrdup, bstrdup0};
use rmpv_misc::clib::strcmp;
use rmpv_misc::cprintf::CArg;
use rmpv_misc::host::Host as MiscHost;
use rmpv_misc::path_utils::{mp_normalize_path, mp_path_strip_trailing_separator};
use rmpv_misc::random::{mp_rand_in_range32, mp_rand_seed};

use crate::clib::{Compar, qsort};
use crate::file_url::mp_file_url_to_filename;
use crate::global::MpvGlobal;
use crate::host::Host;
use crate::msg::{MSGL_ERR, MSGL_V, MSGL_WARN, MpLog};

/// `STREAM_ORIGIN_DIRECT` of `stream/stream.h`.
pub const STREAM_ORIGIN_DIRECT: i32 = 1 << 2;

/// `struct playlist_param`: an option to set while the entry plays.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct PlaylistParam {
    /// `name`.
    pub name: Vec<u8>,
    /// `value`.
    pub value: Vec<u8>,
}

/// `struct playlist_entry *`, not NULL: the number of an entry in
/// [`Playlists`].
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct EntryPtr {
    /// The number.
    pub id: usize,
}

/// `struct playlist *`, not NULL: the number of a playlist in
/// [`Playlists`].
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct PlaylistPtr {
    /// The number.
    pub id: usize,
}

/// `struct playlist_entry`. `num_params` is the length of `params`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
#[expect(clippy::struct_excessive_bools, reason = "the C's fields, one for one")]
pub struct PlaylistEntry {
    /// `pl`: the playlist the entry is in.
    pub pl: Option<PlaylistPtr>,
    /// `pl_index`: its place there, or -1 after it was removed.
    pub pl_index: i32,
    /// `id`.
    pub id: u64,
    /// `filename`.
    pub filename: Option<Vec<u8>>,
    /// `playlist_path`.
    pub playlist_path: Option<Vec<u8>>,
    /// `params`.
    pub params: Vec<PlaylistParam>,
    /// `title`.
    pub title: Option<Vec<u8>>,
    /// `original_index`: `pl_index` before the playlist was shuffled, or -1.
    pub original_index: i32,
    /// `playlist_prev_attempt`.
    pub playlist_prev_attempt: bool,
    /// `init_failed`.
    pub init_failed: bool,
    /// `removed`: `playlist_remove` was called, and the entry is reserved.
    pub removed: bool,
    /// `reloading`.
    pub reloading: bool,
    /// `reserved`: the references besides that of the playlist.
    pub reserved: i32,
    /// `stream_flags`.
    pub stream_flags: i32,
}

/// `struct playlist`. `num_entries` is the length of `entries`.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct Playlist {
    /// `entries`.
    pub entries: Vec<EntryPtr>,
    /// `current`.
    pub current: Option<EntryPtr>,
    /// `current_was_replaced`.
    pub current_was_replaced: bool,
    /// `playlist_completed`.
    pub playlist_completed: bool,
    /// `playlist_started`.
    pub playlist_started: bool,
    /// `playlist_dir`.
    pub playlist_dir: Option<Vec<u8>>,
    /// `id_alloc`: the `id` given out last.
    pub id_alloc: u64,
}

/// Every entry and every playlist, by its number. `None` is an object that
/// was freed.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq, Default))]
pub struct Playlists {
    /// The entries.
    pub entries: Vec<Option<PlaylistEntry>>,
    /// The playlists.
    pub lists: Vec<Option<Playlist>>,
}

/// A table without objects.
#[must_use]
pub fn playlists_new() -> Playlists {
    Playlists {
        entries: Vec::new(),
        lists: Vec::new(),
    }
}

/// `*e`.
///
/// # Panics
///
/// If the entry was freed.
#[must_use]
pub fn entry_ref(w: &Playlists, e: EntryPtr) -> &PlaylistEntry {
    match &w.entries[e.id] {
        Some(entry) => entry,
        None => unreachable!("the entry was freed"),
    }
}

/// `*e`, to write to.
///
/// # Panics
///
/// As [`entry_ref`].
#[must_use]
pub fn entry_mut(w: &mut Playlists, e: EntryPtr) -> &mut PlaylistEntry {
    match &mut w.entries[e.id] {
        Some(entry) => entry,
        None => unreachable!("the entry was freed"),
    }
}

/// `*pl`.
///
/// # Panics
///
/// If the playlist was freed.
#[must_use]
pub fn list_ref(w: &Playlists, pl: PlaylistPtr) -> &Playlist {
    match &w.lists[pl.id] {
        Some(list) => list,
        None => unreachable!("the playlist was freed"),
    }
}

/// `*pl`, to write to.
///
/// # Panics
///
/// As [`list_ref`].
#[must_use]
pub fn list_mut(w: &mut Playlists, pl: PlaylistPtr) -> &mut Playlist {
    match &mut w.lists[pl.id] {
        Some(list) => list,
        None => unreachable!("the playlist was freed"),
    }
}

/// `talloc_zero(NULL, struct playlist)`.
pub fn playlist_new(w: &mut Playlists) -> PlaylistPtr {
    w.lists.push(Some(Playlist {
        entries: Vec::new(),
        current: None,
        current_was_replaced: false,
        playlist_completed: false,
        playlist_started: false,
        playlist_dir: None,
        id_alloc: 0,
    }));
    PlaylistPtr {
        id: w.lists.len() - 1,
    }
}

/// `talloc_free(pl)`: also frees the entries, which are its talloc
/// children.
///
/// # Panics
///
/// If the playlist was freed.
pub fn playlist_free(w: &mut Playlists, pl: PlaylistPtr) {
    let mut n = 0;
    while n < list_ref(w, pl).entries.len() {
        let e = list_ref(w, pl).entries[n];
        w.entries[e.id] = None;
        n += 1;
    }
    w.lists[pl.id] = None;
}

/// `a == b` on two pointers to entries that may be NULL.
fn same_entry(a: Option<EntryPtr>, b: Option<EntryPtr>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.id == b.id,
        (None, None) => true,
        _ => false,
    }
}

/// `e->pl == pl`.
fn is_in(w: &Playlists, e: EntryPtr, pl: PlaylistPtr) -> bool {
    match entry_ref(w, e).pl {
        Some(p) => p.id == pl.id,
        None => false,
    }
}

/// `!at || at->pl == pl`, which the C asserts.
fn is_null_or_in(w: &Playlists, at: Option<EntryPtr>, pl: PlaylistPtr) -> bool {
    match at {
        Some(at) => is_in(w, at, pl),
        None => true,
    }
}

/// `pl->num_entries`, an `int`.
fn num_entries(w: &Playlists, pl: PlaylistPtr) -> i32 {
    list_ref(w, pl).entries.len() as i32
}

/// `playlist_entry_new`. It is in no playlist yet, and its `pl_index` is 0.
pub fn playlist_entry_new<H: MiscHost>(h: &mut H, w: &mut Playlists, filename: &[u8]) -> EntryPtr {
    let filename = match mp_file_url_to_filename(bstr0(filename)) {
        Some(local_filename) => mp_normalize_path(h, &local_filename),
        None => mp_normalize_path(h, filename),
    };
    w.entries.push(Some(PlaylistEntry {
        pl: None,
        pl_index: 0,
        id: 0,
        filename: Some(filename),
        playlist_path: None,
        params: Vec::new(),
        title: None,
        original_index: -1,
        playlist_prev_attempt: false,
        init_failed: false,
        removed: false,
        reloading: false,
        reserved: 0,
        stream_flags: STREAM_ORIGIN_DIRECT,
    }));
    EntryPtr {
        id: w.entries.len() - 1,
    }
}

/// `playlist_entry_add_param`.
pub fn playlist_entry_add_param(w: &mut Playlists, e: EntryPtr, name: &[u8], value: &[u8]) {
    let p = PlaylistParam {
        name: bstrdup(name),
        value: bstrdup(value),
    };
    entry_mut(w, e).params.push(p);
}

/// `playlist_entry_add_params`. `num_params` is the length of `params`.
pub fn playlist_entry_add_params(w: &mut Playlists, e: EntryPtr, params: &[PlaylistParam]) {
    let mut n = 0;
    while n < params.len() {
        playlist_entry_add_param(w, e, &params[n].name, &params[n].value);
        n += 1;
    }
}

/// `playlist_set_params`. `num_params` is the length of `params`.
pub fn playlist_set_params(w: &mut Playlists, pl: PlaylistPtr, params: &[PlaylistParam]) {
    let mut n = 0;
    while n < list_ref(w, pl).entries.len() {
        let e = list_ref(w, pl).entries[n];
        entry_mut(w, e).params = Vec::new();
        playlist_entry_add_params(w, e, params);
        n += 1;
    }
}

/// `playlist_update_indexes`. A negative `end` is the end of the list.
pub fn playlist_update_indexes(w: &mut Playlists, pl: PlaylistPtr, start: i32, end: i32) {
    let num = num_entries(w, pl);
    let start = if start > 0 { start } else { 0 };
    let end = if end < 0 || end > num { num } else { end };

    let mut n = start;
    while n < end {
        let e = list_ref(w, pl).entries[n as usize];
        entry_mut(w, e).pl_index = n;
        n += 1;
    }
}

/// `MP_TARRAY_REMOVE_AT(list, num, at)`.
///
/// # Panics
///
/// If `at` is not in the list, where the C fails its assertion.
fn remove_at(list: &mut Vec<EntryPtr>, at: usize) {
    let removed = list[at];
    let end = list.len() - 1;
    let mut n = at;
    while n < end {
        list[n] = list[n + 1];
        n += 1;
    }
    list.resize(end, removed);
}

/// `MP_TARRAY_INSERT_N_AT(ctx, list, num, at, c)`: makes room for `c`
/// elements at `at`, which hold `fill` where the C leaves them as they are.
///
/// # Panics
///
/// If `at` is past the end, where the C fails its assertion.
fn insert_n_at(list: &mut Vec<EntryPtr>, at: usize, c: usize, fill: EntryPtr) {
    let old_len = list.len();
    assert!(at <= old_len);
    list.resize(old_len + c, fill);
    let mut n = old_len;
    while n > at {
        n -= 1;
        list[n + c] = list[n];
    }
}

/// `at ? at->pl_index : pl->num_entries`.
fn index_of(w: &Playlists, pl: PlaylistPtr, at: Option<EntryPtr>) -> i32 {
    match at {
        Some(at) => entry_ref(w, at).pl_index,
        None => num_entries(w, pl),
    }
}

/// `playlist_insert_at`: puts the entry in the place of `at`, which moves
/// up by one with all entries after it, or at the end for NULL.
///
/// # Panics
///
/// Where the C fails `mp_assert`: an entry without a file name, and an `at`
/// that is not in the playlist.
pub fn playlist_insert_at(w: &mut Playlists, pl: PlaylistPtr, add: EntryPtr, at: Option<EntryPtr>) {
    assert!(entry_ref(w, add).filename.is_some());
    assert!(is_null_or_in(w, at, pl));

    let index = index_of(w, pl, at);
    let list = list_mut(w, pl);
    list.entries.insert(index as usize, add);
    list.id_alloc = list.id_alloc.wrapping_add(1);
    let id = list.id_alloc;

    let entry = entry_mut(w, add);
    entry.pl = Some(pl);
    entry.pl_index = index;
    entry.id = id;

    let num = num_entries(w, pl);
    playlist_update_indexes(w, pl, index, num);
}

/// `playlist_entry_unref`: frees the entry if that was the last reference.
///
/// # Panics
///
/// If the entry is then still in a playlist, where the C fails `mp_assert`.
pub fn playlist_entry_unref(w: &mut Playlists, e: EntryPtr) {
    let entry = entry_mut(w, e);
    entry.reserved -= 1;
    if entry.reserved < 0 {
        assert!(entry.pl.is_none());
        w.entries[e.id] = None;
    }
}

/// `playlist_remove`: takes the entry out of the playlist, and drops the
/// playlist's reference.
///
/// # Panics
///
/// If the entry is not in the playlist, where the C fails `mp_assert`.
pub fn playlist_remove(w: &mut Playlists, pl: PlaylistPtr, entry: EntryPtr) {
    assert!(is_in(w, entry, pl));

    if same_entry(list_ref(w, pl).current, Some(entry)) {
        let next = playlist_entry_get_rel(w, entry, 1);
        let list = list_mut(w, pl);
        list.current = next;
        list.current_was_replaced = true;
    }

    let index = entry_ref(w, entry).pl_index;
    remove_at(&mut list_mut(w, pl).entries, index as usize);
    playlist_update_indexes(w, pl, index, -1);

    let e = entry_mut(w, entry);
    e.pl = None;
    e.pl_index = -1;
    e.removed = true;
    playlist_entry_unref(w, entry);
}

/// `playlist_clear`.
///
/// # Panics
///
/// If `current` is not NULL after all entries were removed, where the C
/// fails `mp_assert`.
pub fn playlist_clear(w: &mut Playlists, pl: PlaylistPtr) {
    let mut n = list_ref(w, pl).entries.len();
    while n > 0 {
        n -= 1;
        let e = list_ref(w, pl).entries[n];
        playlist_remove(w, pl, e);
    }
    let list = list_mut(w, pl);
    assert!(list.current.is_none());
    list.current_was_replaced = false;
    list.playlist_completed = false;
    list.playlist_started = false;
    list.playlist_dir = None;
}

/// `playlist_clear_except_current`.
pub fn playlist_clear_except_current(w: &mut Playlists, pl: PlaylistPtr) {
    let mut n = list_ref(w, pl).entries.len();
    while n > 0 {
        n -= 1;
        remove_unless_current(w, pl, n);
    }
    let list = list_mut(w, pl);
    list.playlist_completed = false;
    list.playlist_started = false;
}

/// The body of the loop of [`playlist_clear_except_current`].
fn remove_unless_current(w: &mut Playlists, pl: PlaylistPtr, n: usize) {
    let e = list_ref(w, pl).entries[n];
    if !same_entry(Some(e), list_ref(w, pl).current) {
        playlist_remove(w, pl, e);
    }
}

/// `playlist_move`: puts the entry in the place of `at`, or at the end for
/// NULL.
///
/// # Panics
///
/// If one of the two is not in the playlist, where the C fails `mp_assert`.
pub fn playlist_move(w: &mut Playlists, pl: PlaylistPtr, entry: EntryPtr, at: Option<EntryPtr>) {
    if same_entry(Some(entry), at) {
        return;
    }

    assert!(is_in(w, entry, pl));
    assert!(is_null_or_in(w, at, pl));

    let index = index_of(w, pl, at);
    list_mut(w, pl).entries.insert(index as usize, entry);

    let mut old_index = entry_ref(w, entry).pl_index;
    if old_index >= index {
        old_index += 1;
    }
    remove_at(&mut list_mut(w, pl).entries, old_index as usize);

    let (low, high) = if index < old_index {
        (index, old_index)
    } else {
        (old_index, index)
    };
    playlist_update_indexes(w, pl, low - 1, high + 1);
}

/// `playlist_append_file`.
pub fn playlist_append_file<H: MiscHost>(
    h: &mut H,
    w: &mut Playlists,
    pl: PlaylistPtr,
    filename: &[u8],
) {
    let e = playlist_entry_new(h, w, filename);
    playlist_insert_at(w, pl, e, None);
}

/// `playlist_populate_playlist_path`. In C the entries share one copy of
/// `path`.
pub fn playlist_populate_playlist_path(w: &mut Playlists, pl: PlaylistPtr, path: &[u8]) {
    let mut n = 0;
    while n < list_ref(w, pl).entries.len() {
        let e = list_ref(w, pl).entries[n];
        entry_mut(w, e).playlist_path = Some(bstrdup0(path));
        n += 1;
    }
}

/// The first loop of [`playlist_shuffle`].
fn set_original_indexes(w: &mut Playlists, pl: PlaylistPtr) {
    let mut n = 0;
    while n < list_ref(w, pl).entries.len() {
        let e = list_ref(w, pl).entries[n];
        entry_mut(w, e).original_index = n as i32;
        n += 1;
    }
}

/// `playlist_shuffle`.
pub fn playlist_shuffle<H: MiscHost>(h: &mut H, w: &mut Playlists, pl: PlaylistPtr) {
    set_original_indexes(w, pl);
    let mut state = mp_rand_seed(h, 0);
    let num = num_entries(w, pl);
    let mut n = 0;
    while n < num - 1 {
        let j = mp_rand_in_range32(&mut state, n as u32, num as u32);
        list_mut(w, pl).entries.swap(n as usize, j as usize);
        n += 1;
    }
    playlist_update_indexes(w, pl, 0, -1);
}

/// `CMP_INT`.
fn cmp_int(a: i32, b: i32) -> i32 {
    if a == b {
        0
    } else if a > b {
        1
    } else {
        -1
    }
}

/// `cmp_unshuffle`.
///
/// It is no order on a list in which only some entries have an
/// `original_index`: it compares such an entry with one that has none by
/// `original_index`, and the same two the other way round by `pl_index`.
#[must_use]
pub fn cmp_unshuffle(w: &Playlists, a: EntryPtr, b: EntryPtr) -> i32 {
    let ea = entry_ref(w, a);
    let eb = entry_ref(w, b);

    if ea.original_index >= 0 && ea.original_index != eb.original_index {
        return cmp_int(ea.original_index, eb.original_index);
    }
    cmp_int(ea.pl_index, eb.pl_index)
}

impl Compar<EntryPtr> for Playlists {
    fn compar(&self, a: EntryPtr, b: EntryPtr) -> i32 {
        cmp_unshuffle(self, a, b)
    }
}

/// `playlist_unshuffle`.
pub fn playlist_unshuffle(w: &mut Playlists, pl: PlaylistPtr) {
    let mut entries = core::mem::replace(&mut list_mut(w, pl).entries, Vec::new());
    qsort(&mut entries, w);
    list_mut(w, pl).entries = entries;
    playlist_update_indexes(w, pl, 0, -1);
}

/// `playlist_get_first`.
#[must_use]
pub fn playlist_get_first(w: &Playlists, pl: PlaylistPtr) -> Option<EntryPtr> {
    let list = list_ref(w, pl);
    if list.entries.is_empty() {
        None
    } else {
        Some(list.entries[0])
    }
}

/// `playlist_get_last`.
#[must_use]
pub fn playlist_get_last(w: &Playlists, pl: PlaylistPtr) -> Option<EntryPtr> {
    let list = list_ref(w, pl);
    if list.entries.is_empty() {
        None
    } else {
        Some(list.entries[list.entries.len() - 1])
    }
}

/// `playlist_get_next`.
///
/// # Panics
///
/// Where the C fails `mp_assert`: a `direction` other than -1 and 1, and a
/// `current` that is not in the playlist.
#[must_use]
pub fn playlist_get_next(w: &Playlists, pl: PlaylistPtr, direction: i32) -> Option<EntryPtr> {
    assert!(direction == -1 || direction == 1);
    let list = list_ref(w, pl);
    let Some(current) = list.current else {
        if list.playlist_completed && direction < 0 {
            return playlist_entry_from_index(w, pl, num_entries(w, pl) - 1);
        }
        if !list.playlist_started && direction > 0 {
            return playlist_entry_from_index(w, pl, 0);
        }
        return None;
    };
    assert!(is_in(w, current, pl));
    if direction < 0 {
        return playlist_entry_get_rel(w, current, -1);
    }
    if list.current_was_replaced {
        Some(current)
    } else {
        playlist_entry_get_rel(w, current, 1)
    }
}

/// `playlist_entry_get_rel`.
///
/// # Panics
///
/// If `direction` is not -1 or 1, where the C fails `mp_assert`.
#[must_use]
pub fn playlist_entry_get_rel(w: &Playlists, e: EntryPtr, direction: i32) -> Option<EntryPtr> {
    assert!(direction == -1 || direction == 1);
    match entry_ref(w, e).pl {
        Some(pl) => playlist_entry_from_index(w, pl, entry_ref(w, e).pl_index + direction),
        None => None,
    }
}

/// `strcmp(a, b) == 0`, false if one of them is NULL.
fn same_path(a: &Option<Vec<u8>>, b: &Option<Vec<u8>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => strcmp(a, b) == 0,
        _ => false,
    }
}

/// `pl->current->playlist_path`.
fn current_path(w: &Playlists, pl: PlaylistPtr) -> &Option<Vec<u8>> {
    match list_ref(w, pl).current {
        Some(current) => &entry_ref(w, current).playlist_path,
        None => unreachable!("the C reads through a NULL current"),
    }
}

/// The condition of the loop of [`playlist_get_first_in_next_playlist`].
fn in_current_playlist(w: &Playlists, pl: PlaylistPtr, entry: Option<EntryPtr>) -> bool {
    match entry {
        Some(e) => {
            let path = &entry_ref(w, e).playlist_path;
            path.is_some() && same_path(path, current_path(w, pl))
        }
        None => false,
    }
}

/// `playlist_get_first_in_next_playlist`.
///
/// # Panics
///
/// As [`playlist_get_next`]. Also if `current` is NULL where the C reads
/// its path: it does for an entry with a path, and always for a `direction`
/// of -1, unless there is no next entry.
#[must_use]
pub fn playlist_get_first_in_next_playlist(
    w: &Playlists,
    pl: PlaylistPtr,
    direction: i32,
) -> Option<EntryPtr> {
    let mut entry = playlist_get_next(w, pl, direction);
    if entry.is_none() {
        return None;
    }

    while in_current_playlist(w, pl, entry) {
        entry = match entry {
            Some(e) => playlist_entry_get_rel(w, e, direction),
            None => None,
        };
    }

    if direction < 0 {
        return match current_path(w, pl) {
            Some(path) => playlist_get_first_in_same_playlist(w, entry, path),
            None => playlist_get_first_in_same_playlist(w, entry, b""),
        };
    }
    entry
}

/// `talloc_strdup_append(playlist_path, "/")` after
/// `mp_path_strip_trailing_separator(playlist_path)`, on a copy of `path`.
fn with_one_separator(path: &[u8]) -> Vec<u8> {
    let mut stripped = bstrdup0(path);
    mp_path_strip_trailing_separator(&mut stripped);
    let mut out = bstrdup0(&stripped);
    out.push(b'/');
    out
}

/// `prev && prev->playlist_path && strcmp(prev->playlist_path,
/// entry->playlist_path) == 0`.
fn has_path_of(w: &Playlists, prev: Option<EntryPtr>, entry: EntryPtr) -> bool {
    match prev {
        Some(prev) => same_path(
            &entry_ref(w, prev).playlist_path,
            &entry_ref(w, entry).playlist_path,
        ),
        None => false,
    }
}

/// `playlist_get_first_in_same_playlist`. A NULL `current_playlist_path` is
/// the empty string, which `bstr0` makes the same.
#[must_use]
pub fn playlist_get_first_in_same_playlist(
    w: &Playlists,
    entry: Option<EntryPtr>,
    current_playlist_path: &[u8],
) -> Option<EntryPtr> {
    let Some(first) = entry else {
        return None;
    };
    let Some(path) = &entry_ref(w, first).playlist_path else {
        return entry;
    };
    if bstr_startswith(bstr0(current_playlist_path), &with_one_separator(path)) {
        return entry;
    }

    let mut first = first;
    let mut prev = playlist_entry_get_rel(w, first, -1);
    while has_path_of(w, prev, first) {
        if let Some(p) = prev {
            first = p;
        }
        prev = playlist_entry_get_rel(w, first, -1);
    }
    Some(first)
}

/// `playlist_set_stream_flags`.
pub fn playlist_set_stream_flags(w: &mut Playlists, pl: PlaylistPtr, flags: i32) {
    let mut n = 0;
    while n < list_ref(w, pl).entries.len() {
        let e = list_ref(w, pl).entries[n];
        entry_mut(w, e).stream_flags = flags;
        n += 1;
    }
}

/// `playlist_transfer_entries_to`: moves the entries of `source_pl` to the
/// places from `dst_index` on, and gives them new ids.
///
/// Returns the id of the first one, or 0. `current` of `source_pl` stays as
/// it is.
///
/// # Panics
///
/// Where the C fails an assertion: if both are the same playlist, or
/// `dst_index` is not in `0..=num_entries`.
pub fn playlist_transfer_entries_to(
    w: &mut Playlists,
    pl: PlaylistPtr,
    dst_index: i32,
    source_pl: PlaylistPtr,
) -> i64 {
    assert!(pl.id != source_pl.id);
    let first = playlist_get_first(w, source_pl);

    let count = num_entries(w, source_pl);
    let fill = EntryPtr { id: 0 };
    let entries = &mut list_mut(w, pl).entries;
    insert_n_at(entries, dst_index as usize, count as usize, fill);

    let mut n = 0;
    while n < count {
        transfer_entry(w, pl, dst_index + n, source_pl, n as usize);
        n += 1;
    }

    playlist_update_indexes(w, pl, dst_index + count, -1);
    let source = list_mut(w, source_pl);
    source.entries = Vec::new();
    let playlist_completed = source.playlist_completed;
    let playlist_started = source.playlist_started;

    let list = list_mut(w, pl);
    list.playlist_completed = playlist_completed;
    list.playlist_started = playlist_started;

    match first {
        Some(first) => entry_ref(w, first).id as i64,
        None => 0,
    }
}

/// The body of the loop of [`playlist_transfer_entries_to`]: moves entry `n`
/// of `source_pl` to the place `index`.
fn transfer_entry(
    w: &mut Playlists,
    pl: PlaylistPtr,
    index: i32,
    source_pl: PlaylistPtr,
    n: usize,
) {
    let e = list_ref(w, source_pl).entries[n];
    let list = list_mut(w, pl);
    list.id_alloc = list.id_alloc.wrapping_add(1);
    let id = list.id_alloc;
    list.entries[index as usize] = e;

    let entry = entry_mut(w, e);
    entry.pl = Some(pl);
    entry.pl_index = index;
    entry.id = id;
}

/// `playlist_transfer_entries`: moves the entries of `source_pl` to the
/// places after `current`, or to the end without one.
///
/// # Panics
///
/// As [`playlist_transfer_entries_to`]. With `current_was_replaced` set the
/// C leaves one more place, so it fails `mp_assert` if `current` is the last
/// entry.
pub fn playlist_transfer_entries(
    w: &mut Playlists,
    pl: PlaylistPtr,
    source_pl: PlaylistPtr,
) -> i64 {
    let num = num_entries(w, pl);
    let mut add_at = num;
    if let Some(current) = list_ref(w, pl).current {
        add_at = entry_ref(w, current).pl_index + 1;
        if list_ref(w, pl).current_was_replaced {
            add_at += 1;
        }
    }
    assert!(add_at >= 0);
    assert!(add_at <= num);

    playlist_transfer_entries_to(w, pl, add_at, source_pl)
}

/// `playlist_append_entries`.
///
/// # Panics
///
/// As [`playlist_transfer_entries_to`].
pub fn playlist_append_entries(w: &mut Playlists, pl: PlaylistPtr, source_pl: PlaylistPtr) -> i64 {
    let num = num_entries(w, pl);
    playlist_transfer_entries_to(w, pl, num, source_pl)
}

/// `playlist_entry_to_index`: -1 if `e` is NULL or not in the playlist.
#[must_use]
pub fn playlist_entry_to_index(w: &Playlists, pl: PlaylistPtr, e: Option<EntryPtr>) -> i32 {
    match e {
        Some(e) if is_in(w, e, pl) => entry_ref(w, e).pl_index,
        _ => -1,
    }
}

/// `playlist_entry_count`.
#[must_use]
pub fn playlist_entry_count(w: &Playlists, pl: PlaylistPtr) -> i32 {
    num_entries(w, pl)
}

/// `playlist_entry_from_index`.
#[must_use]
pub fn playlist_entry_from_index(w: &Playlists, pl: PlaylistPtr, index: i32) -> Option<EntryPtr> {
    if index >= 0 && index < num_entries(w, pl) {
        Some(list_ref(w, pl).entries[index as usize])
    } else {
        None
    }
}

/// `struct mp_cancel *`, possibly NULL: `None`, or the number of the
/// object. `playlist.c` only passes it on.
#[derive(Clone, Copy)]
#[cfg_attr(not(aeneas), derive(Debug, PartialEq, Eq))]
pub struct Cancel {
    /// The number of the object, `None` for NULL.
    pub ptr: Option<u64>,
}

/// The fields of `struct demuxer_params` that `playlist_parse_file` sets.
/// The others are 0.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct DemuxerParams {
    /// `force_format`.
    pub force_format: Vec<u8>,
    /// `stream_flags`.
    pub stream_flags: i32,
}

/// The `struct demuxer *` that [`Host::demux_open_url`] opened, with the
/// fields that `playlist_parse_file` reads.
#[cfg_attr(not(aeneas), derive(Debug, Clone, PartialEq, Eq))]
pub struct Demuxer {
    /// The number of the demuxer.
    pub id: u64,
    /// `playlist`, which the demuxer owns.
    pub playlist: Option<PlaylistPtr>,
    /// `filetype`.
    pub filetype: Option<Vec<u8>>,
}

/// `d->filetype && strcmp(d->filetype, "hls") == 0`.
fn is_hls(d: &Demuxer) -> bool {
    match &d.filetype {
        Some(filetype) => strcmp(filetype, b"hls") == 0,
        None => false,
    }
}

/// The part of [`playlist_parse_file`] that takes the entries out of the
/// demuxer's playlist, if it has one.
fn take_playlist<H: Host>(
    h: &mut H,
    w: &mut Playlists,
    log: MpLog,
    d: &Demuxer,
    file: &[u8],
) -> Option<PlaylistPtr> {
    let Some(source) = d.playlist else {
        return None;
    };
    let ret = playlist_new(w);
    playlist_populate_playlist_path(w, source, file);
    playlist_transfer_entries(w, ret, source);
    if is_hls(d) {
        h.mp_msg(
            log,
            MSGL_WARN,
            b"This might be a HLS stream. For correct operation, \
              pass it to the player\ndirectly. Don't use --playlist.\n",
            &[],
        );
    }
    Some(ret)
}

/// The messages at the end of [`playlist_parse_file`].
fn report_parsed<H: Host>(h: &mut H, w: &Playlists, log: MpLog, ret: Option<PlaylistPtr>) {
    let Some(ret) = ret else {
        h.mp_msg(log, MSGL_ERR, b"Error while parsing playlist\n", &[]);
        return;
    };
    h.mp_msg(log, MSGL_V, b"Playlist successfully parsed\n", &[]);
    if num_entries(w, ret) == 0 {
        h.mp_msg(log, MSGL_WARN, b"Warning: empty playlist\n", &[]);
    }
}

/// `playlist_parse_file`.
///
/// # Panics
///
/// If the playlist of the demuxer was freed.
pub fn playlist_parse_file<H: Host>(
    h: &mut H,
    w: &mut Playlists,
    file: &[u8],
    cancel: Cancel,
    global: MpvGlobal,
) -> Option<PlaylistPtr> {
    let parent = h.global_log(global);
    let log = h.mp_log_new(parent, b"!playlist_parser");
    h.mp_msg(
        log,
        MSGL_V,
        b"Parsing playlist file %s...\n",
        &[CArg::Str(Some(file))],
    );

    let path = h.mp_get_user_path(global, file);
    let p = DemuxerParams {
        force_format: b"playlist".to_vec(),
        stream_flags: STREAM_ORIGIN_DIRECT,
    };
    let Some(d) = h.demux_open_url(w, &path, &p, cancel, global) else {
        h.talloc_free_log(log);
        return None;
    };

    let ret = take_playlist(h, w, log, &d, file);
    h.demux_free(w, d);
    report_parsed(h, w, log, ret);
    h.talloc_free_log(log);
    ret
}

/// `pl->entries[i]->playlist_path && !strcmp(pl->entries[i]->filename,
/// pl->entries[i]->playlist_path)`.
fn is_its_own_playlist(e: &PlaylistEntry) -> bool {
    e.playlist_path.is_some() && same_path(&e.filename, &e.playlist_path)
}

/// `playlist_set_current`: makes the entry that is the playlist file itself
/// the current one.
pub fn playlist_set_current(w: &mut Playlists, pl: PlaylistPtr) {
    if list_ref(w, pl).playlist_dir.is_none() {
        return;
    }

    let num = list_ref(w, pl).entries.len();
    let mut i = 0;
    while i < num && !is_its_own_playlist(entry_ref(w, list_ref(w, pl).entries[i])) {
        i += 1;
    }
    if i < num {
        let e = list_ref(w, pl).entries[i];
        list_mut(w, pl).current = Some(e);
    }
}
