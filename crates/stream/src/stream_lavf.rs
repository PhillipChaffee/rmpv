//! Port of `stream/stream_lavf.c`.
//!
//! libavformat is behind [`crate::avio`]; `AVDictionary` and the helpers
//! of `common/av_common.c` are in [`crate::av_common`]. What the C does
//! itself is here: which URLs it rewrites or hands to a demuxer, the
//! options it sets, the protocol lists, and what it reads back from the
//! opened context.

use rmpv_misc::bstr::{bstr_eatstart0, bstr_equals0, bstr0};
use rmpv_misc::clib::{cstr_at, strcmp, strlen, strncmp};
use rmpv_misc::path_utils::mp_split_proto;

use crate::av_common::{
    AvDictionary, av_dict_new, av_dict_set, mp_avdict_print_unset, mp_set_avdict,
};
use crate::avio::{
    AVERROR_PROTOCOL_NOT_FOUND, AVIO_FLAG_READ, AVIO_FLAG_WRITE, AVIO_SEEKABLE_NORMAL, AvioContext,
    SEEK_SET,
};
use crate::backend::{
    self, CloseFn, ControlArg, ControlFn, FillBufferFn, GetProtocolsFn, GetSizeFn, Open2Fn, OpenFn,
    SeekFn, StreamInfo, WriteBufferFn, stream_info,
};
use crate::cookies::cookies_lavf;
use crate::global::MpvGlobal;
use crate::host::Host;
use crate::msg::{MSGL_ERR, MSGL_V, MpLog};
use crate::network::{MpNetworkOpts, mp_parse_icy_metadata};
use crate::printf::{conv_lld, conv_s, done, put, text_new};
use crate::stream::{
    STREAM_CTRL_AVSEEK, STREAM_CTRL_GET_METADATA, STREAM_CTRL_HAS_AVSEEK, STREAM_ERROR, STREAM_OK,
    STREAM_ORIGIN_NET, STREAM_ORIGIN_UNSAFE, STREAM_UNSUPPORTED, STREAM_WRITE, Stream,
    mp_url_escape, stream_drop_buffers,
};
use crate::tags::MpTags;

/// `http_like`.
fn http_like() -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    list.push(b"http".to_vec());
    list.push(b"https".to_vec());
    list.push(b"mmsh".to_vec());
    list.push(b"mmshttp".to_vec());
    list.push(b"httproxy".to_vec());
    list
}

/// `fill_buffer`. `buffer` has room for `max_len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn fill_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &mut [u8], max_len: i32) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Lavf(pb) => {
            let r = h.avio_read_partial(pb, buffer, max_len);
            if r <= 0 { -1 } else { r }
        }
        _ => unreachable!("not a stream_lavf stream"),
    }
}

/// `write_buffer`. `buffer` holds `len` bytes.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn write_buffer<H: Host>(h: &mut H, s: &mut Stream, buffer: &[u8], len: i32) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Lavf(pb) => {
            h.avio_write(pb, buffer, len);
            h.avio_flush(pb);
            if h.avio_error(pb) != 0 {
                return -1;
            }
            len
        }
        _ => unreachable!("not a stream_lavf stream"),
    }
}

/// `seek`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn seek<H: Host>(h: &mut H, s: &mut Stream, newpos: i64) -> i32 {
    match &mut s.priv_ {
        backend::Priv::Lavf(pb) => {
            if h.avio_seek(pb, newpos, SEEK_SET) < 0 {
                return 0;
            }
            1
        }
        _ => unreachable!("not a stream_lavf stream"),
    }
}

/// `get_size`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn get_size<H: Host>(h: &mut H, s: &mut Stream) -> i64 {
    match &mut s.priv_ {
        backend::Priv::Lavf(pb) => h.avio_size(pb),
        _ => unreachable!("not a stream_lavf stream"),
    }
}

/// `close_f`. The context is taken out of the stream, where the C leaves
/// a pointer to freed memory.
pub fn close_f<H: Host>(h: &mut H, st: &mut Stream) {
    let pb = core::mem::replace(&mut st.priv_, backend::Priv::Null);
    match pb {
        backend::Priv::Lavf(pb) => {
            let _ = h.avio_close(pb);
        }
        _ => {}
    }
}

/// `has_read_seek` of `control`.
fn has_read_seek() -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    list.push(b"rtmp".to_vec());
    list.push(b"rtmpt".to_vec());
    list.push(b"rtmpe".to_vec());
    list.push(b"rtmpte".to_vec());
    list.push(b"rtmps".to_vec());
    list.push(b"rtmpts".to_vec());
    list.push(b"mmsh".to_vec());
    list
}

/// The case `STREAM_CTRL_AVSEEK` of `control`.
fn control_avseek<H: Host>(h: &mut H, s: &mut Stream, arg: &ControlArg) -> i32 {
    let r = match &mut s.priv_ {
        backend::Priv::Lavf(pb) => match arg {
            ControlArg::Avseek(c) => h.avio_seek_time(pb, c.stream_index, c.timestamp, c.flags),
            _ => unreachable!("arg is not a struct stream_avseek"),
        },
        _ => unreachable!("not a stream_lavf stream"),
    };
    if r >= 0 {
        stream_drop_buffers(h, s);
        return 1;
    }
    STREAM_UNSUPPORTED
}

/// The case `STREAM_CTRL_HAS_AVSEEK` of `control`.
fn control_has_avseek<H: Host>(h: &mut H, s: &mut Stream) -> i32 {
    let (proto, read_seek) = match &mut s.priv_ {
        backend::Priv::Lavf(pb) => (h.avio_protocol_name(pb), h.avio_has_read_seek(pb)),
        _ => unreachable!("not a stream_lavf stream"),
    };
    let list = has_read_seek();
    let mut found = false;
    let mut n = 0;
    while !found && n < list.len() {
        match &proto {
            Some(proto) => {
                if read_seek && strcmp(proto, &list[n]) == 0 {
                    found = true;
                }
            }
            None => {}
        }
        n += 1;
    }
    if found { 1 } else { STREAM_UNSUPPORTED }
}

/// `control`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's, or `arg` is not what
/// `cmd` takes.
pub fn control<H: Host>(h: &mut H, s: &mut Stream, cmd: i32, arg: &mut ControlArg) -> i32 {
    if cmd == STREAM_CTRL_AVSEEK {
        return control_avseek(h, s, arg);
    }
    if cmd == STREAM_CTRL_HAS_AVSEEK {
        return control_has_avseek(h, s);
    }
    if cmd == STREAM_CTRL_GET_METADATA {
        let tags = read_icy(h, s);
        let found = tags.is_some();
        match arg {
            ControlArg::Metadata(out) => *out = tags,
            _ => unreachable!("arg is not a struct mp_tags **"),
        }
        if found {
            return 1;
        }
    }
    STREAM_UNSUPPORTED
}

/// `interrupt_cb`, on the stream that is its `ctx`.
#[must_use]
pub fn interrupt_cb<H: Host>(h: &mut H, ctx: &Stream) -> i32 {
    if h.mp_cancel_test(&ctx.cancel) { 1 } else { 0 }
}

/// `mp_get_user_path(.., global, file)` if `file` is not the empty string,
/// which is where `cookies_lavf` reads no file.
fn cookies_path<H: Host>(h: &mut H, g: &MpvGlobal, file: &[u8]) -> Vec<u8> {
    if cstr_at(file, 0) != 0 {
        return h.mp_get_user_path(g, file);
    }
    Vec::new()
}

/// The cookie option of `mp_setup_av_network_options`.
fn setup_cookies<H: Host>(
    h: &mut H,
    dict: &mut AvDictionary,
    opts: &MpNetworkOpts,
    g: &MpvGlobal,
    log: &MpLog,
) {
    if opts.cookies_enabled {
        let file = match &opts.cookies_file {
            Some(file) => cookies_path(h, g, file),
            None => Vec::new(),
        };
        let cookies = cookies_lavf(h, g, log, &file);
        if cstr_at(&cookies, 0) != 0 {
            av_dict_set(dict, b"cookies", &cookies);
        }
    }
}

/// `av_dict_set(dict, key, mp_get_user_path(.., global, file), 0)` if
/// `file` is not NULL.
fn setup_file<H: Host>(
    h: &mut H,
    dict: &mut AvDictionary,
    key: &[u8],
    file: &Option<Vec<u8>>,
    g: &MpvGlobal,
) {
    match file {
        Some(file) => {
            let file = h.mp_get_user_path(g, file);
            av_dict_set(dict, key, &file);
        }
        None => {}
    }
}

/// `talloc_asprintf_append(s, "<pre>%s<post>", arg)`.
fn append_format(s: &mut Vec<u8>, pre: &[u8], arg: &[u8], post: &[u8]) {
    let mut t = text_new();
    put(&mut t, pre);
    put(&mut t, conv_s(arg, -1));
    put(&mut t, post);
    match done(t) {
        Some(text) => s.extend_from_slice(&text),
        None => {}
    }
}

/// The `headers` option of `mp_setup_av_network_options`.
fn setup_headers(dict: &mut AvDictionary, opts: &MpNetworkOpts) {
    let mut cust_headers = Vec::new();
    match &opts.referrer {
        Some(referrer) => append_format(&mut cust_headers, b"Referer: ", referrer, b"\r\n"),
        None => {}
    }
    let mut n = 0;
    while n < opts.http_header_fields.len() {
        append_format(&mut cust_headers, b"", &opts.http_header_fields[n], b"\r\n");
        n += 1;
    }
    if strlen(&cust_headers) != 0 {
        av_dict_set(dict, b"headers", &cust_headers);
    }
}

/// The `timeout` option of `mp_setup_av_network_options`.
fn setup_timeout<H: Host>(
    h: &mut H,
    dict: &mut AvDictionary,
    target_fmt: Option<&[u8]>,
    opts: &MpNetworkOpts,
    log: &MpLog,
) {
    if h.double_gt_zero(opts.timeout) {
        let rtsp = match target_fmt {
            Some(target_fmt) => strcmp(target_fmt, b"rtsp") == 0,
            None => false,
        };
        if rtsp {
            h.mp_msg(
                log,
                MSGL_V,
                b"Broken FFmpeg RTSP API => not setting timeout.\n",
                &[],
            );
        } else {
            // `snprintf(buf, sizeof(buf), "%lld", ..)`, which cannot fail.
            let buf = conv_lld(h.double_micros(opts.timeout));
            av_dict_set(dict, b"timeout", &buf);
        }
    }
}

/// `mp_setup_av_network_options`. `target_fmt` is `None` for NULL.
pub fn mp_setup_av_network_options<H: Host>(
    h: &mut H,
    dict: &mut AvDictionary,
    target_fmt: Option<&[u8]>,
    g: &MpvGlobal,
    log: &MpLog,
) {
    let opts = h.get_network_opts(g);

    // HTTP specific options (other protocols ignore them)
    match &opts.useragent {
        Some(useragent) => av_dict_set(dict, b"user_agent", useragent),
        None => {}
    }
    setup_cookies(h, dict, &opts, g, log);
    let tls_verify: &[u8] = if opts.tls_verify { b"1" } else { b"0" };
    av_dict_set(dict, b"tls_verify", tls_verify);
    setup_file(h, dict, b"ca_file", &opts.tls_ca_file, g);
    setup_file(h, dict, b"cert_file", &opts.tls_cert_file, g);
    setup_file(h, dict, b"key_file", &opts.tls_key_file, g);
    setup_headers(dict, &opts);
    av_dict_set(dict, b"icy", b"1");
    setup_timeout(h, dict, target_fmt, &opts, log);
    match &opts.http_proxy {
        Some(http_proxy) => {
            if cstr_at(http_proxy, 0) != 0 {
                av_dict_set(dict, b"http_proxy", http_proxy);
            }
        }
        None => {}
    }

    let avopts = h.get_stream_lavf_avopts(g);
    mp_set_avdict(dict, &avopts);
}

/// `PROTO(...)`: a protocol and its aliases.
fn proto(name: &[u8], alias1: &[u8], alias2: &[u8]) -> Vec<Vec<u8>> {
    let mut list = Vec::new();
    list.push(name.to_vec());
    if !alias1.is_empty() {
        list.push(alias1.to_vec());
    }
    if !alias2.is_empty() {
        list.push(alias2.to_vec());
    }
    list
}

/// `safe_protos`: the safe protocols and their aliases.
fn safe_protos() -> Vec<Vec<Vec<u8>>> {
    let mut list = Vec::new();
    list.push(proto(b"data", b"", b""));
    list.push(proto(b"gopher", b"", b""));
    list.push(proto(b"gophers", b"", b""));
    list.push(proto(b"http", b"dav", b"webdav"));
    list.push(proto(b"httpproxy", b"", b""));
    list.push(proto(b"https", b"davs", b"webdavs"));
    list.push(proto(b"ipfs", b"", b""));
    list.push(proto(b"ipns", b"", b""));
    list.push(proto(b"mmsh", b"mms", b"mmshttp"));
    list.push(proto(b"mmst", b"", b""));
    list.push(proto(b"rist", b"", b""));
    list.push(proto(b"rtmp", b"", b""));
    list.push(proto(b"rtmpe", b"", b""));
    list.push(proto(b"rtmps", b"", b""));
    list.push(proto(b"rtmpt", b"", b""));
    list.push(proto(b"rtmpte", b"", b""));
    list.push(proto(b"rtmpts", b"", b""));
    list.push(proto(b"rtp", b"", b""));
    list.push(proto(b"srt", b"", b""));
    list.push(proto(b"srtp", b"", b""));
    list
}

/// The inner loops of `get_safe_protocols` for one protocol of the
/// library: appends the entry of `safe` it names, with its aliases.
fn append_safe(protocols: &mut Vec<Vec<u8>>, safe: &[Vec<Vec<u8>>], ffmpeg_proto: &[u8]) {
    let mut found = false;
    let mut j = 0;
    while !found && j < safe.len() {
        if strcmp(ffmpeg_proto, &safe[j][0]) == 0 {
            let mut k = 0;
            while k < safe[j].len() {
                protocols.push(safe[j][k].clone());
                k += 1;
            }
            found = true;
        }
        j += 1;
    }
}

/// `get_safe_protocols`. The list has no NULL at its end.
#[must_use]
pub fn get_safe_protocols<H: Host>(h: &mut H) -> Vec<Vec<u8>> {
    let mut protocols = Vec::new();
    let ffmpeg_demuxers = h.mp_get_lavf_demuxers();
    let ffmpeg_protos = h.mp_get_lavf_protocols();
    let safe = safe_protos();

    let mut i = 0;
    while i < ffmpeg_protos.len() {
        append_safe(&mut protocols, &safe, &ffmpeg_protos[i]);
        i += 1;
    }

    // rtsp is a demuxer not protocol in ffmpeg so it is handled separately
    let mut found = false;
    i = 0;
    while !found && i < ffmpeg_demuxers.len() {
        if strcmp(b"rtsp", &ffmpeg_demuxers[i]) == 0 {
            protocols.push(b"rtsp".to_vec());
            protocols.push(b"rtsps".to_vec());
            found = true;
        }
        i += 1;
    }

    protocols
}

/// Whether `name` is in `list`.
fn in_list(list: &[Vec<u8>], name: &[u8]) -> bool {
    let mut found = false;
    let mut j = 0;
    while !found && j < list.len() {
        if strcmp(name, &list[j]) == 0 {
            found = true;
        }
        j += 1;
    }
    found
}

/// Whether `get_unsafe_protocols` skips `name` as a protocol mpv has
/// itself: `bluray` or `dvd`.
fn is_builtin(name: &[u8]) -> bool {
    if strcmp(name, b"bluray") == 0 {
        return true;
    }
    strcmp(name, b"dvd") == 0
}

/// `get_unsafe_protocols`. The list has no NULL at its end.
#[must_use]
pub fn get_unsafe_protocols<H: Host>(h: &mut H) -> Vec<Vec<u8>> {
    let mut protocols = Vec::new();
    let safe_protocols = get_safe_protocols(h);
    let ffmpeg_protos = h.mp_get_lavf_protocols();

    let mut i = 0;
    while i < ffmpeg_protos.len() {
        let safe_protocol = in_list(&safe_protocols, &ffmpeg_protos[i]);
        // Skip to avoid name conflict with builtin mpv protocol.
        if !is_builtin(&ffmpeg_protos[i]) && !safe_protocol {
            protocols.push(ffmpeg_protos[i].clone());
        }
        i += 1;
    }

    protocols.push(b"ffmpeg".to_vec());
    protocols.push(b"lavf".to_vec());

    protocols
}

/// Whether `proto` is in `http_like`.
fn is_http_like(proto: &[u8]) -> bool {
    let list = http_like();
    let mut found = false;
    let mut n = 0;
    while !found && n < list.len() {
        if bstr_equals0(proto, &list[n]) {
            found = true;
        }
        n += 1;
    }
    found
}

/// `normalize_url`: `filename`, a C string, with the invalid characters
/// of an http URL escaped. The talloc parent is dropped.
#[must_use]
pub fn normalize_url(filename: &[u8]) -> Vec<u8> {
    let filename = bstr0(filename);
    let (proto, _) = mp_split_proto(filename, &filename[filename.len()..]);
    if is_http_like(proto) {
        // Escape everything but reserved characters.
        // Also don't double-scape, so include '%'.
        return mp_url_escape(filename, Some(b":/?#[]@!$&'()*+,;=%"));
    }
    filename.to_vec()
}

/// `filename` without `prefix`, if it starts with it.
fn skip_prefix<'a>(filename: &'a [u8], prefix: &[u8]) -> &'a [u8] {
    if strncmp(filename, prefix, prefix.len()) == 0 {
        return &filename[prefix.len()..];
    }
    filename
}

/// `stream->url` without the prefixes of `prefix` (`lavf://` and
/// `ffmpeg://`), each taken off once, in the order of the list.
fn strip_prefixes(url: &[u8]) -> &[u8] {
    skip_prefix(skip_prefix(url, b"lavf://"), b"ffmpeg://")
}

/// The demuxer libavformat opens `filename` with itself, or `None`.
fn lavf_demuxer_of(filename: &[u8]) -> Option<Vec<u8>> {
    if strncmp(filename, b"rtsp:", 5) == 0 || strncmp(filename, b"rtsps:", 6) == 0 {
        Some(b"rtsp".to_vec())
    } else if strncmp(filename, b"rtp:", 4) == 0 {
        Some(b"rtp".to_vec())
    } else {
        None
    }
}

/// `bstr_eatstart0(&s, a) || bstr_eatstart0(&s, b)`.
fn eatstart_either<'a>(s: &'a [u8], a: &[u8], b: &[u8]) -> (bool, &'a [u8]) {
    let (found, rest) = bstr_eatstart0(s, a);
    if found {
        return (true, rest);
    }
    bstr_eatstart0(s, b)
}

/// `scheme` followed by `rest`.
fn with_scheme(scheme: &[u8], rest: &[u8]) -> Vec<u8> {
    let mut out = scheme.to_vec();
    out.extend_from_slice(rest);
    out
}

/// The rewriting of `open_f`: `mms://` and `mmshttp://` become `mmsh://`,
/// `dav://` and `webdav://` become `http://`, `davs://` and `webdavs://`
/// become `https://`.
fn rewrite_scheme(filename: &[u8]) -> Vec<u8> {
    let (found, rest) = eatstart_either(filename, b"mms://", b"mmshttp://");
    if found {
        return with_scheme(b"mmsh://", rest);
    }
    let (found, rest) = eatstart_either(filename, b"dav://", b"webdav://");
    if found {
        return with_scheme(b"http://", rest);
    }
    let (found, rest) = eatstart_either(filename, b"davs://", b"webdavs://");
    if found {
        return with_scheme(b"https://", rest);
    }
    filename.to_vec()
}

/// `stream->info->stream_origin == STREAM_ORIGIN_NET`.
fn origin_is_net(st: &Stream) -> bool {
    stream_info(&st.info).stream_origin == STREAM_ORIGIN_NET
}

/// The part of `open_f` after `avio_open2` succeeded.
fn open_finish<H: Host>(h: &mut H, st: &mut Stream, pb: AvioContext) {
    if h.avio_has_av_class(&pb) {
        match h.av_opt_get(&pb, b"mime_type") {
            Some(mt) => st.mime_type = Some(mt),
            None => {}
        }
        match h.av_opt_get(&pb, b"location") {
            Some(location) => {
                if cstr_at(&location, 0) != 0 {
                    st.effective_url = Some(location);
                }
            }
            None => {}
        }
    }

    st.seekable = h.avio_seekable(&pb) & AVIO_SEEKABLE_NORMAL != 0;
    st.priv_ = backend::Priv::Lavf(pb);
    st.seek = if st.seekable {
        SeekFn::LavfSeek
    } else {
        SeekFn::Null
    };
    st.fill_buffer = FillBufferFn::LavfFillBuffer;
    st.write_buffer = WriteBufferFn::LavfWriteBuffer;
    st.get_size = GetSizeFn::LavfGetSize;
    st.control = ControlFn::LavfControl;
    st.close = CloseFn::LavfCloseF;
    // enable cache (should be avoided for files, but no way to detect this)
    st.streaming = true;
    if origin_is_net(st) {
        st.is_network = true;
    }
}

/// `open_f`.
pub fn open_f<H: Host>(h: &mut H, st: &mut Stream) -> i32 {
    st.seek = SeekFn::Null;
    st.seekable = false;

    let flags = if st.mode == STREAM_WRITE {
        AVIO_FLAG_WRITE
    } else {
        AVIO_FLAG_READ
    };

    let url = st.url.clone();
    let filename = strip_prefixes(&url);
    // URLs that libavformat handles in a demuxer rather than in a protocol.
    // The demuxer opens the URL itself, so there is no stream layer and
    // demux_lavf does all the real work.
    match lavf_demuxer_of(filename) {
        Some(lavf_demuxer) => {
            st.demuxer = Some(b"lavf".to_vec());
            st.lavf_type = Some(lavf_demuxer);
            st.streaming = true;
            if origin_is_net(st) {
                st.is_network = true;
            }
            return STREAM_OK;
        }
        None => {}
    }

    let filename = rewrite_scheme(filename);

    let mut dict = av_dict_new();
    av_dict_set(&mut dict, b"reconnect", b"1");
    av_dict_set(&mut dict, b"reconnect_delay_max", b"7");

    mp_setup_av_network_options(h, &mut dict, None, &st.global, &st.log);

    let filename = normalize_url(&filename);

    if strncmp(&filename, b"rtmp", 4) == 0 {
        st.demuxer = Some(b"lavf".to_vec());
        st.lavf_type = Some(b"flv".to_vec());
        // Setting timeout enables listen mode - force it to disabled.
        av_dict_set(&mut dict, b"timeout", b"0");
    }

    let (err, pb) = h.avio_open2(&filename, flags, &st.cancel, &mut dict);
    let pb = match pb {
        Some(pb) => pb,
        None => {
            if err == AVERROR_PROTOCOL_NOT_FOUND {
                h.mp_msg(
                    &st.log,
                    MSGL_ERR,
                    b"Protocol not found. Make sure FFmpeg is compiled with networking support.\n",
                    &[],
                );
            }
            return STREAM_ERROR;
        }
    };

    mp_avdict_print_unset(h, &st.log, MSGL_V, &dict);

    open_finish(h, st, pb);
    STREAM_OK
}

/// `read_icy`.
///
/// # Panics
///
/// If the stream's `priv` is not this backend's.
pub fn read_icy<H: Host>(h: &mut H, s: &mut Stream) -> Option<MpTags> {
    let (icy_header, icy_packet) = match &mut s.priv_ {
        backend::Priv::Lavf(pb) => {
            if !h.avio_has_av_class(pb) {
                return None;
            }
            (
                h.av_opt_get(pb, b"icy_metadata_headers"),
                h.av_opt_get(pb, b"icy_metadata_packet"),
            )
        }
        _ => unreachable!("not a stream_lavf stream"),
    };
    let icy_header = match icy_header {
        Some(icy_header) => icy_header,
        None => Vec::new(),
    };
    let icy_packet = match icy_packet {
        Some(icy_packet) => icy_packet,
        None => Vec::new(),
    };

    // Send a metadata update only 1. on start, and 2. on a new metadata packet.
    // To detect new packages, set the icy_metadata_packet to "-" once we've
    // read it (a bit hacky, but works).
    let mut res = None;
    let packet = bstr0(&icy_packet);
    if !bstr_equals0(packet, b"-") {
        res = mp_parse_icy_metadata(h, s, bstr0(&icy_header), packet);
    }

    if res.is_some() {
        match &mut s.priv_ {
            backend::Priv::Lavf(pb) => {
                let _ = h.av_opt_set(pb, b"icy_metadata_packet", b"-");
            }
            _ => {}
        }
    }

    res
}

/// `stream_info_ffmpeg`.
#[must_use]
pub fn stream_info_ffmpeg() -> StreamInfo {
    StreamInfo {
        name: b"ffmpeg".to_vec(),
        open: OpenFn::LavfOpenF,
        open2: Open2Fn::Null,
        protocols: None,
        get_protocols: GetProtocolsFn::LavfGetSafeProtocols,
        can_write: true,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_NET,
    }
}

/// `stream_info_ffmpeg_unsafe`: unlike the above it is not marked as
/// safe, and can hold protocols which may do insecure things.
#[must_use]
pub fn stream_info_ffmpeg_unsafe() -> StreamInfo {
    StreamInfo {
        name: b"ffmpeg".to_vec(),
        open: OpenFn::LavfOpenF,
        open2: Open2Fn::Null,
        protocols: None,
        get_protocols: GetProtocolsFn::LavfGetUnsafeProtocols,
        can_write: true,
        local_fs: false,
        stream_origin: STREAM_ORIGIN_UNSAFE,
    }
}
