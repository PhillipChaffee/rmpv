//! `FFmpeg` for both sides of a test of `common/av_common.c`.
//!
//! [`recorded`] records the calls that either side makes, and can let some of
//! them fail: see `shim/av_shim.c`. It installs the libraries that `libmpv.a`
//! is linked with as what `rmpv_common::real::avlib` calls.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::{null, null_mut, with_exposed_provenance, with_exposed_provenance_mut};
use std::sync::{Arc, Once};

use rmpv_common::avutil::{
    AvChannelCustom, AvChannelLayout, AvDictionary, AvDictionaryEntry, AvRational,
};
use rmpv_common::ffmpeg::{
    AvClass, AvCodec, AvCodecContext, AvCodecDescriptor, AvCodecParameters, AvFormatContext,
    AvFrame, AvIoContext, AvObject, AvOption, AvOutputFormat, AvPacket, AvPacketSideData, AvStream,
};
use rmpv_common::real::avlib::{self, AvLib};
use rmpv_misc_difftest::ffi::{self, borrow};
use rmpv_misc_difftest::input::cstring;
use rmpv_misc_difftest::{c, copy_cstr, copy_out};

use crate::opt_cstr;

/// Which calls into `FFmpeg` fail, and what `av_cpu_count` returns.
#[derive(Debug, Clone, Copy, Default)]
pub struct Script {
    /// Call `n` that can fail does so if bit `n` is set.
    pub fail: u64,
    /// The result of `av_cpu_count`.
    pub cpus: i32,
}

/// Runs `f`, which calls the C or the port, and returns its result with the
/// calls into `FFmpeg` it made on this thread, one a line.
pub fn recorded<T>(script: Script, f: impl FnOnce() -> T) -> (T, String) {
    install();
    c!(dt_av_record(script.fail, script.cpus));
    let result = f();
    let calls = take_text(c!(dt_av_recorded()));
    (result, String::from_utf8_lossy(&calls).into_owned())
}

/// Copies the malloc'ed string `text` and frees it.
#[must_use]
pub fn take_text(text: *mut c_char) -> Vec<u8> {
    let copy = copy_cstr(text);
    c!(free(text.cast()));
    copy
}

/// Installs the library once for the process.
pub fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| avlib::install(Some(Arc::new(Linked))));
}

/// `AVCodecParameters` of the C with the buffers it points to, which belong
/// to Rust.
#[derive(Debug)]
pub struct CParameters {
    /// The struct.
    pub par: Box<ffi::AvCodecParameters>,
    _extradata: Vec<u8>,
    _map: Vec<ffi::AvChannelCustom>,
    _side_data: Vec<ffi::AvPacketSideData>,
    _bytes: Vec<Vec<u8>>,
}

/// The pointer of a buffer, NULL if it is empty.
const fn ptr_or_null<T>(buf: &[T]) -> *const T {
    if buf.is_empty() { null() } else { buf.as_ptr() }
}

/// The `AVRational` of the C.
#[must_use]
pub const fn to_c_rational(a: AvRational) -> ffi::AvRational {
    ffi::AvRational {
        num: a.num,
        den: a.den,
    }
}

/// The `AVRational` of the port.
#[must_use]
pub const fn from_c_rational(a: ffi::AvRational) -> AvRational {
    AvRational {
        num: a.num,
        den: a.den,
    }
}

/// The parameters as the C has them.
#[must_use]
pub fn to_c_parameters(p: &AvCodecParameters) -> CParameters {
    let map: Vec<_> = p
        .ch_layout
        .map
        .iter()
        .map(|e| ffi::AvChannelCustom {
            id: e.id,
            name: e.name,
            opaque: e.opaque,
        })
        .collect();
    let bytes: Vec<_> = p.coded_side_data.iter().map(|d| d.data.clone()).collect();
    let side_data: Vec<_> = p
        .coded_side_data
        .iter()
        .zip(&bytes)
        .map(|(d, bytes)| ffi::AvPacketSideData {
            data: bytes.as_ptr(),
            size: bytes.len(),
            r#type: d.r#type,
        })
        .collect();
    let extradata = p.extradata.clone();
    let par = Box::new(ffi::AvCodecParameters {
        codec_type: p.codec_type,
        codec_id: p.codec_id,
        codec_tag: p.codec_tag,
        extradata: ptr_or_null(&extradata),
        extradata_size: p.extradata_size,
        format: p.format,
        bit_rate: p.bit_rate,
        bits_per_coded_sample: p.bits_per_coded_sample,
        bits_per_raw_sample: p.bits_per_raw_sample,
        profile: p.profile,
        level: p.level,
        width: p.width,
        height: p.height,
        sample_aspect_ratio: to_c_rational(p.sample_aspect_ratio),
        field_order: p.field_order,
        color_range: p.color_range,
        color_primaries: p.color_primaries,
        color_trc: p.color_trc,
        color_space: p.color_space,
        chroma_location: p.chroma_location,
        video_delay: p.video_delay,
        channel_layout: p.channel_layout,
        channels: p.channels,
        sample_rate: p.sample_rate,
        block_align: p.block_align,
        frame_size: p.frame_size,
        initial_padding: p.initial_padding,
        trailing_padding: p.trailing_padding,
        seek_preroll: p.seek_preroll,
        ch_layout: ffi::AvChannelLayout {
            order: p.ch_layout.order,
            nb_channels: p.ch_layout.nb_channels,
            u: if map.is_empty() {
                p.ch_layout.mask
            } else {
                map.as_ptr().expose_provenance() as u64
            },
            opaque: p.ch_layout.opaque,
        },
        framerate: to_c_rational(p.framerate),
        coded_side_data: ptr_or_null(&side_data),
        nb_coded_side_data: side_data.len() as c_int,
    });
    CParameters {
        par,
        _extradata: extradata,
        _map: map,
        _side_data: side_data,
        _bytes: bytes,
    }
}

/// A copy of a layout of the C.
#[must_use]
pub fn from_c_layout(l: &ffi::AvChannelLayout) -> AvChannelLayout {
    let custom = l.order == rmpv_common::avutil::AV_CHANNEL_ORDER_CUSTOM;
    let count = if custom { l.nb_channels as usize } else { 0 };
    let map: *const ffi::AvChannelCustom = with_exposed_provenance(l.u as usize);
    AvChannelLayout {
        order: l.order,
        nb_channels: l.nb_channels,
        mask: if custom { 0 } else { l.u },
        map: (0..count)
            .map(|n| {
                let e = borrow::<ffi::AvChannelCustom>(map.wrapping_add(n).cast());
                AvChannelCustom {
                    id: e.id,
                    name: e.name,
                    opaque: e.opaque,
                }
            })
            .collect(),
        opaque: l.opaque,
    }
}

/// A copy of parameters that the C allocated. Its extradata has
/// `AV_INPUT_BUFFER_PADDING_SIZE` bytes more than it says.
#[must_use]
pub fn from_c_parameters(par: *const ffi::AvCodecParameters) -> AvCodecParameters {
    let p = borrow::<ffi::AvCodecParameters>(par.cast());
    let extradata_len = if p.extradata.is_null() {
        0
    } else {
        p.extradata_size as usize + 64
    };
    AvCodecParameters {
        codec_type: p.codec_type,
        codec_id: p.codec_id,
        codec_tag: p.codec_tag,
        extradata: copy_out(p.extradata, extradata_len),
        extradata_size: p.extradata_size,
        format: p.format,
        bit_rate: p.bit_rate,
        bits_per_coded_sample: p.bits_per_coded_sample,
        bits_per_raw_sample: p.bits_per_raw_sample,
        profile: p.profile,
        level: p.level,
        width: p.width,
        height: p.height,
        sample_aspect_ratio: from_c_rational(p.sample_aspect_ratio),
        field_order: p.field_order,
        color_range: p.color_range,
        color_primaries: p.color_primaries,
        color_trc: p.color_trc,
        color_space: p.color_space,
        chroma_location: p.chroma_location,
        video_delay: p.video_delay,
        channel_layout: p.channel_layout,
        channels: p.channels,
        sample_rate: p.sample_rate,
        block_align: p.block_align,
        frame_size: p.frame_size,
        initial_padding: p.initial_padding,
        trailing_padding: p.trailing_padding,
        seek_preroll: p.seek_preroll,
        ch_layout: from_c_layout(&p.ch_layout),
        framerate: from_c_rational(p.framerate),
        coded_side_data: (0..p.nb_coded_side_data as usize)
            .map(|n| {
                let d = borrow::<ffi::AvPacketSideData>(p.coded_side_data.wrapping_add(n).cast());
                AvPacketSideData {
                    data: copy_out(d.data, d.size),
                    r#type: d.r#type,
                }
            })
            .collect(),
    }
}

/// The packet as the C has it.
#[must_use]
pub const fn to_c_packet(p: &AvPacket) -> ffi::AvPacket {
    ffi::AvPacket {
        buf: p.buf,
        pts: p.pts,
        dts: p.dts,
        data: p.data,
        size: p.size,
        stream_index: p.stream_index,
        flags: p.flags,
        side_data: p.side_data,
        side_data_elems: p.side_data_elems,
        duration: p.duration,
        pos: p.pos,
        opaque: p.opaque,
        opaque_ref: p.opaque_ref,
        time_base: to_c_rational(p.time_base),
    }
}

/// The packet as the port has it.
#[must_use]
pub const fn from_c_packet(p: &ffi::AvPacket) -> AvPacket {
    AvPacket {
        buf: p.buf,
        pts: p.pts,
        dts: p.dts,
        data: p.data,
        size: p.size,
        stream_index: p.stream_index,
        flags: p.flags,
        side_data: p.side_data,
        side_data_elems: p.side_data_elems,
        duration: p.duration,
        pos: p.pos,
        opaque: p.opaque,
        opaque_ref: p.opaque_ref,
        time_base: from_c_rational(p.time_base),
    }
}

/// `&priv_class`, or `None` if `priv_class` is NULL.
fn class_at(priv_class: *const *const c_void) -> Option<AvObject> {
    (!borrow::<*const c_void>(priv_class.cast()).is_null()).then(|| AvObject {
        id: number(priv_class),
    })
}

/// The pointer as the number that the port has for it.
fn number<T>(ptr: *const T) -> u64 {
    ptr.expose_provenance() as u64
}

/// The pointer that the port has as the number `id`.
const fn pointer(id: u64) -> *mut c_void {
    with_exposed_provenance_mut(id as usize)
}

fn from_c_oformat(format: *const ffi::AvOutputFormat) -> Option<AvOutputFormat> {
    if format.is_null() {
        return None;
    }
    let p = borrow::<ffi::AvOutputFormat>(format.cast());
    Some(AvOutputFormat {
        ptr: number(format),
        name: copy_cstr(p.name),
        long_name: opt_cstr(p.long_name),
        flags: p.flags,
        codec_tag: p.codec_tag,
        priv_class: class_at(&raw const p.priv_class),
    })
}

const fn to_c_oformat(format: &AvOutputFormat) -> *const ffi::AvOutputFormat {
    with_exposed_provenance(format.ptr as usize)
}

/// The dictionary as the C has it, which `av_dict_free` frees.
#[must_use]
pub fn to_c_dictionary(dict: &AvDictionary) -> *mut c_void {
    let mut c_dict = null_mut();
    for e in &dict.elems {
        let (key, value) = (cstring(&e.key), cstring(&e.value));
        // 64 is AV_DICT_MULTIKEY, which keeps every entry.
        c!(av_dict_set(
            &raw mut c_dict,
            key.as_ptr().cast(),
            value.as_ptr().cast(),
            64
        ));
    }
    c_dict
}

/// A copy of a dictionary of the C.
fn from_c_dictionary(dict: *mut c_void) -> AvDictionary {
    let mut elems = Vec::new();
    let mut entry = null();
    loop {
        // 2 is AV_DICT_IGNORE_SUFFIX.
        entry = c!(av_dict_get(dict, c"".as_ptr(), entry, 2));
        if entry.is_null() {
            return AvDictionary { elems };
        }
        let e = borrow::<ffi::AvDictionaryEntry>(entry.cast());
        elems.push(AvDictionaryEntry {
            key: copy_cstr(e.key),
            value: copy_cstr(e.value),
        });
    }
}

/// `s` as a C string, or NULL.
fn opt_cstring(s: Option<&[u8]>) -> (Option<Vec<u8>>, *const c_char) {
    let s = s.map(cstring);
    let ptr = s.as_ref().map_or(null(), |s| s.as_ptr().cast());
    (s, ptr)
}

/// `av_dict_set(m, key, value, 0)`.
fn set_metadata(m: *mut *mut c_void, key: &[u8], value: Option<&[u8]>) {
    let key = cstring(key);
    let (_value, value) = opt_cstring(value);
    c!(av_dict_set(m, key.as_ptr().cast(), value, 0));
}

fn from_c_codec(codec: *const ffi::AvCodec) -> Option<AvCodec> {
    if codec.is_null() {
        return None;
    }
    let p = borrow::<ffi::AvCodec>(codec.cast());
    Some(AvCodec {
        ptr: codec.expose_provenance() as u64,
        name: copy_cstr(p.name),
        long_name: opt_cstr(p.long_name),
        r#type: p.r#type,
        id: p.id,
        is_decoder: c!(av_codec_is_decoder(codec)) != 0,
        is_encoder: c!(av_codec_is_encoder(codec)) != 0,
        capabilities: p.capabilities,
        priv_class: class_at(&raw const p.priv_class),
    })
}

fn from_c_descriptor(desc: *const ffi::AvCodecDescriptor) -> Option<AvCodecDescriptor> {
    if desc.is_null() {
        return None;
    }
    let p = borrow::<ffi::AvCodecDescriptor>(desc.cast());
    Some(AvCodecDescriptor {
        id: p.id,
        name: opt_cstr(p.name),
        long_name: opt_cstr(p.long_name),
        props: p.props,
    })
}

/// The pointer of a context.
const fn context(avctx: AvCodecContext) -> *mut c_void {
    with_exposed_provenance_mut(avctx.id as usize)
}

/// The pointer of an object with options.
const fn object(obj: AvObject) -> *mut c_void {
    with_exposed_provenance_mut(obj.id as usize)
}

/// The `FFmpeg` that `libmpv.a` is linked with. Every call goes through the
/// recorder of `shim/av_shim.c`, as the C's calls do.
struct Linked;

impl AvLib for Linked {
    fn avcodec_parameters_alloc(&self) -> Option<AvCodecParameters> {
        let p = c!(avcodec_parameters_alloc());
        if p.is_null() {
            return None;
        }
        let copy = from_c_parameters(p);
        c!(dt_av_parameters_free(p));
        Some(copy)
    }

    fn avcodec_parameters_copy(&self, dst: &mut AvCodecParameters, src: &AvCodecParameters) -> i32 {
        let src = to_c_parameters(src);
        let mut out = to_c_parameters(&rmpv_common::ffmpeg::av_codec_parameters_new());
        let ret = c!(avcodec_parameters_copy(
            &raw mut *out.par,
            &raw const *src.par
        ));
        *dst = from_c_parameters(&raw const *out.par);
        c!(dt_av_parameters_clear(&raw mut *out.par));
        ret
    }

    fn avcodec_parameters_to_context(&self, codec: AvCodecContext, par: &AvCodecParameters) -> i32 {
        let par = to_c_parameters(par);
        c!(avcodec_parameters_to_context(
            context(codec),
            &raw const *par.par
        ))
    }

    fn av_mallocz(&self, size: usize) -> Option<Vec<u8>> {
        let p = c!(av_mallocz(size));
        if p.is_null() {
            return None;
        }
        let copy = copy_out(p.cast(), size);
        c!(dt_av_free(p));
        Some(copy)
    }

    fn avctx_codec_type(&self, avctx: AvCodecContext) -> i32 {
        c!(dt_avctx_codec_type(context(avctx)))
    }

    fn avctx_set_codec_type(&self, avctx: AvCodecContext, codec_type: i32) {
        c!(dt_avctx_set_codec_type(context(avctx), codec_type));
    }

    fn avctx_codec_id(&self, avctx: AvCodecContext) -> i32 {
        c!(dt_avctx_codec_id(context(avctx)))
    }

    fn avctx_set_codec_id(&self, avctx: AvCodecContext, codec_id: i32) {
        c!(dt_avctx_set_codec_id(context(avctx), codec_id));
    }

    fn avctx_set_thread_count(&self, avctx: AvCodecContext, thread_count: i32) {
        c!(dt_avctx_set_thread_count(context(avctx), thread_count));
    }

    fn avctx_profile(&self, avctx: AvCodecContext) -> i32 {
        c!(dt_avctx_profile(context(avctx)))
    }

    fn avctx_codec(&self, avctx: AvCodecContext) -> Option<AvCodec> {
        from_c_codec(c!(dt_avctx_codec(context(avctx))))
    }

    fn avctx_codec_descriptor(&self, avctx: AvCodecContext) -> Option<AvCodecDescriptor> {
        from_c_descriptor(c!(dt_avctx_codec_descriptor(context(avctx))))
    }

    fn av_packet_unref(&self, pkt: &mut AvPacket) {
        let mut p = to_c_packet(pkt);
        c!(av_packet_unref(&raw mut p));
        *pkt = from_c_packet(&p);
    }

    fn av_packet_free(&self, pkt: &mut Option<AvPacket>) {
        let mut p = pkt.as_ref().map_or(null_mut(), |pkt| {
            let pkt = to_c_packet(pkt);
            c!(dt_av_packet_new(&raw const pkt))
        });
        c!(av_packet_free(&raw mut p));
        *pkt = None;
    }

    fn av_cpu_count(&self) -> i32 {
        c!(av_cpu_count())
    }

    fn av_codec_iterate(&self, opaque: &mut u64) -> Option<AvCodec> {
        from_c_codec(c!(av_codec_iterate(opaque)))
    }

    fn av_demuxer_iterate(&self, opaque: &mut u64) -> Option<Vec<u8>> {
        // `name` is the first field of an AVInputFormat.
        let format = c!(av_demuxer_iterate(opaque));
        (!format.is_null()).then(|| copy_cstr(*borrow::<*const c_char>(format.cast())))
    }

    fn avio_enum_protocols(&self, opaque: &mut u64, output: i32) -> Option<Vec<u8>> {
        opt_cstr(c!(avio_enum_protocols(opaque, output)))
    }

    fn avcodec_descriptor_get(&self, id: i32) -> Option<AvCodecDescriptor> {
        from_c_descriptor(c!(avcodec_descriptor_get(id)))
    }

    fn avcodec_descriptor_get_by_name(&self, name: &[u8]) -> Option<AvCodecDescriptor> {
        let name = cstring(name);
        from_c_descriptor(c!(avcodec_descriptor_get_by_name(name.as_ptr().cast())))
    }

    fn avcodec_find_decoder(&self, id: i32) -> Option<AvCodec> {
        from_c_codec(c!(avcodec_find_decoder(id)))
    }

    fn avcodec_find_decoder_by_name(&self, name: &[u8]) -> Option<AvCodec> {
        let name = cstring(name);
        from_c_codec(c!(avcodec_find_decoder_by_name(name.as_ptr().cast())))
    }

    fn av_get_profile_name(&self, codec: &AvCodec, profile: i32) -> Option<Vec<u8>> {
        let codec = with_exposed_provenance(codec.ptr as usize);
        opt_cstr(c!(av_get_profile_name(codec, profile)))
    }

    fn avcodec_profile_name(&self, codec_id: i32, profile: i32) -> Option<Vec<u8>> {
        opt_cstr(c!(avcodec_profile_name(codec_id, profile)))
    }

    fn av_opt_next(&self, obj: AvObject, prev: u64) -> Option<AvOption> {
        let prev = with_exposed_provenance(prev as usize);
        let opt = c!(av_opt_next(object(obj), prev));
        if opt.is_null() {
            return None;
        }
        let o = borrow::<ffi::AvOption>(opt.cast());
        Some(AvOption {
            ptr: opt.expose_provenance() as u64,
            name: copy_cstr(o.name),
            help: opt_cstr(o.help),
            offset: o.offset,
            r#type: o.r#type,
            flags: o.flags,
            unit: opt_cstr(o.unit),
        })
    }

    fn av_opt_set(&self, obj: AvObject, name: &[u8], val: &[u8], search_flags: i32) -> i32 {
        let (name, val) = (cstring(name), cstring(val));
        c!(av_opt_set(
            object(obj),
            name.as_ptr().cast(),
            val.as_ptr().cast(),
            search_flags
        ))
    }

    fn av_log_set_callback(&self, mpv: bool) {
        c!(dt_av_log_set_callback(mpv));
    }

    fn avformat_network_init(&self) -> i32 {
        c!(avformat_network_init())
    }

    fn av_class(&self, obj: AvObject) -> Option<AvClass> {
        let mut has_item_name = false;
        let class_name = opt_cstr(c!(dt_av_class(object(obj), &raw mut has_item_name)))?;
        Some(AvClass {
            class_name,
            has_item_name,
        })
    }

    fn av_class_item_name(&self, obj: AvObject) -> Option<Vec<u8>> {
        opt_cstr(c!(dt_av_class_item_name(object(obj))))
    }

    fn avformat_has_iformat(&self, s: AvObject) -> bool {
        c!(dt_avformat_has_iformat(object(s)))
    }

    fn avcodec_version(&self) -> u32 {
        c!(avcodec_version())
    }

    fn avfilter_version(&self) -> u32 {
        c!(avfilter_version())
    }

    fn avformat_version(&self) -> u32 {
        c!(avformat_version())
    }

    fn avutil_version(&self) -> u32 {
        c!(avutil_version())
    }

    fn swresample_version(&self) -> u32 {
        c!(swresample_version())
    }

    fn swscale_version(&self) -> u32 {
        c!(swscale_version())
    }

    fn av_version_info(&self) -> Vec<u8> {
        copy_cstr(c!(av_version_info()))
    }
    fn avformat_alloc_context(&self) -> AvFormatContext {
        AvFormatContext {
            id: number(c!(avformat_alloc_context())),
        }
    }

    fn avformat_free_context(&self, s: AvFormatContext) {
        c!(avformat_free_context(pointer(s.id)));
    }

    fn av_guess_format(
        &self,
        short_name: Option<&[u8]>,
        filename: &[u8],
    ) -> Option<AvOutputFormat> {
        let (_short_name, short_name) = opt_cstring(short_name);
        let filename = cstring(filename);
        from_c_oformat(c!(av_guess_format(
            short_name,
            filename.as_ptr().cast(),
            null()
        )))
    }

    fn avformat_oformat(&self, s: AvFormatContext) -> Option<AvOutputFormat> {
        from_c_oformat(c!(dt_muxer_oformat(pointer(s.id))))
    }

    fn avformat_set_oformat(&self, s: AvFormatContext, oformat: &AvOutputFormat) {
        c!(dt_muxer_set_oformat(pointer(s.id), to_c_oformat(oformat)));
    }

    fn avformat_pb(&self, s: AvFormatContext) -> AvIoContext {
        AvIoContext {
            id: number(*borrow::<*mut c_void>(
                c!(dt_muxer_pb(pointer(s.id))).cast(),
            )),
        }
    }

    fn avformat_set_metadata(&self, s: AvFormatContext, key: &[u8], value: &[u8]) {
        set_metadata(c!(dt_muxer_metadata(pointer(s.id))), key, Some(value));
    }

    fn avio_closep(&self, s: AvFormatContext) -> i32 {
        c!(avio_closep(c!(dt_muxer_pb(pointer(s.id)))))
    }

    fn avformat_new_stream(&self, s: AvFormatContext) -> AvStream {
        AvStream {
            id: number(c!(avformat_new_stream(pointer(s.id), null()))),
        }
    }

    fn av_stream_index(&self, st: AvStream) -> i32 {
        c!(dt_stream_index(pointer(st.id)))
    }

    fn av_stream_time_base(&self, st: AvStream) -> AvRational {
        from_c_rational(c!(dt_stream_time_base(pointer(st.id))))
    }

    fn av_stream_set_time_base(&self, st: AvStream, time_base: AvRational) {
        c!(dt_stream_set_time_base(
            pointer(st.id),
            to_c_rational(time_base)
        ));
    }

    fn av_stream_codecpar_copy(&self, st: AvStream, src: &AvCodecParameters) -> i32 {
        let src = to_c_parameters(src);
        c!(avcodec_parameters_copy(
            c!(dt_stream_codecpar(pointer(st.id))),
            &raw const *src.par
        ))
    }

    fn avformat_write_header(&self, s: AvFormatContext, options: &mut Option<AvDictionary>) -> i32 {
        let Some(dict) = options else {
            return c!(avformat_write_header(pointer(s.id), null_mut()));
        };
        let mut c_dict = to_c_dictionary(dict);
        let ret = c!(avformat_write_header(pointer(s.id), &raw mut c_dict));
        *dict = from_c_dictionary(c_dict);
        c!(av_dict_free(&raw mut c_dict));
        ret
    }

    fn av_write_trailer(&self, s: AvFormatContext) -> i32 {
        c!(av_write_trailer(pointer(s.id)))
    }

    fn av_interleaved_write_frame(&self, s: AvFormatContext, pkt: &mut AvPacket) -> i32 {
        let mut p = to_c_packet(pkt);
        let ret = c!(av_interleaved_write_frame(pointer(s.id), &raw mut p));
        *pkt = from_c_packet(&p);
        ret
    }

    fn av_packet_alloc(&self) -> Option<AvPacket> {
        take_packet(c!(av_packet_alloc()))
    }

    fn av_strdup(&self, s: &[u8]) -> Option<Vec<u8>> {
        let copy = c!(av_strdup(cstring(s).as_ptr().cast()));
        let bytes = opt_cstr(copy);
        c!(dt_av_free(copy.cast()));
        bytes
    }

    fn avformat_url(&self, s: AvFormatContext) -> Vec<u8> {
        copy_cstr(c!(dt_muxer_url(pointer(s.id))))
    }

    fn avformat_set_url(&self, s: AvFormatContext, url: Vec<u8>) {
        c!(dt_muxer_set_url(
            pointer(s.id),
            cstring(&url).as_ptr().cast()
        ));
    }

    fn avformat_stream(&self, s: AvFormatContext, index: i32) -> AvStream {
        AvStream {
            id: number(c!(dt_muxer_stream(pointer(s.id), index))),
        }
    }

    fn avio_open(&self, s: AvFormatContext, url: &[u8], flags: i32) -> i32 {
        let pb = c!(dt_muxer_pb(pointer(s.id)));
        c!(avio_open(pb, cstring(url).as_ptr().cast(), flags))
    }

    fn avio_open2(&self, s: AvFormatContext, url: &[u8], flags: i32) -> i32 {
        let pb = c!(dt_muxer_pb(pointer(s.id)));
        c!(avio_open2(
            pb,
            cstring(url).as_ptr().cast(),
            flags,
            null(),
            null_mut()
        ))
    }

    fn avio_size(&self, s: AvIoContext) -> i64 {
        c!(avio_size(pointer(s.id)))
    }

    fn av_stream_codec_type(&self, st: AvStream) -> i32 {
        c!(dt_stream_codec_type(pointer(st.id)))
    }

    fn av_stream_set_sample_aspect_ratio(&self, st: AvStream, sample_aspect_ratio: AvRational) {
        c!(dt_stream_set_sar(
            pointer(st.id),
            to_c_rational(sample_aspect_ratio)
        ));
    }

    fn av_muxer_iterate(&self, opaque: &mut u64) -> Option<AvOutputFormat> {
        from_c_oformat(c!(av_muxer_iterate(opaque)))
    }

    fn av_guess_codec(&self, fmt: &AvOutputFormat, filename: &[u8], r#type: i32) -> i32 {
        let filename = cstring(filename);
        c!(av_guess_codec(
            to_c_oformat(fmt),
            null(),
            filename.as_ptr().cast(),
            null(),
            r#type
        ))
    }

    fn avcodec_find_encoder(&self, id: i32) -> Option<AvCodec> {
        from_c_codec(c!(avcodec_find_encoder(id)))
    }

    fn avcodec_find_encoder_by_name(&self, name: &[u8]) -> Option<AvCodec> {
        from_c_codec(c!(avcodec_find_encoder_by_name(
            cstring(name).as_ptr().cast()
        )))
    }

    fn avcodec_alloc_context3(&self, codec: &Option<AvCodec>) -> AvCodecContext {
        let codec = codec.as_ref().map_or(0, |codec| codec.ptr);
        AvCodecContext {
            id: number(c!(avcodec_alloc_context3(pointer(codec).cast()))),
        }
    }

    fn avcodec_free_context(&self, avctx: AvCodecContext) {
        let mut avctx = context(avctx);
        c!(avcodec_free_context(&raw mut avctx));
    }

    fn av_free_avctx(&self, avctx: AvCodecContext) {
        c!(av_free(context(avctx)));
    }

    fn avcodec_is_open(&self, avctx: AvCodecContext) -> bool {
        c!(avcodec_is_open(context(avctx))) != 0
    }

    fn avcodec_open2(&self, avctx: AvCodecContext, codec: &AvCodec) -> i32 {
        c!(avcodec_open2(
            context(avctx),
            pointer(codec.ptr).cast(),
            null_mut()
        ))
    }

    fn avcodec_parameters_from_context(
        &self,
        par: &mut AvCodecParameters,
        codec: AvCodecContext,
    ) -> i32 {
        let mut out = to_c_parameters(&rmpv_common::ffmpeg::av_codec_parameters_new());
        let ret = c!(avcodec_parameters_from_context(
            &raw mut *out.par,
            context(codec)
        ));
        *par = from_c_parameters(&raw const *out.par);
        c!(dt_av_parameters_clear(&raw mut *out.par));
        ret
    }

    fn avcodec_send_frame(&self, avctx: AvCodecContext, frame: Option<AvFrame>) -> i32 {
        let frame = frame.map_or(0, |frame| frame.ptr);
        c!(avcodec_send_frame(context(avctx), pointer(frame)))
    }

    fn avcodec_receive_packet(&self, avctx: AvCodecContext, avpkt: &mut AvPacket) -> i32 {
        let mut p = to_c_packet(avpkt);
        let ret = c!(avcodec_receive_packet(context(avctx), &raw mut p));
        *avpkt = from_c_packet(&p);
        ret
    }

    fn avctx_flags(&self, avctx: AvCodecContext) -> i32 {
        c!(dt_avctx_flags(context(avctx)))
    }

    fn avctx_set_flags(&self, avctx: AvCodecContext, flags: i32) {
        c!(dt_avctx_set_flags(context(avctx), flags));
    }

    fn avctx_set_stats_in(&self, avctx: AvCodecContext, stats_in: Vec<u8>) {
        // The text stays until the process ends, which is long enough.
        c!(dt_avctx_set_stats_in(
            context(avctx),
            cstring(&stats_in).leak().as_ptr().cast()
        ));
    }

    fn avctx_stats_out(&self, avctx: AvCodecContext) -> Option<Vec<u8>> {
        opt_cstr(c!(dt_avctx_stats_out(context(avctx))))
    }

    fn avctx_set_strict_std_compliance(&self, avctx: AvCodecContext, strict_std_compliance: i32) {
        c!(dt_avctx_set_strict(context(avctx), strict_std_compliance));
    }

    fn avctx_time_base(&self, avctx: AvCodecContext) -> AvRational {
        from_c_rational(c!(dt_avctx_time_base(context(avctx))))
    }

    fn av_codec_get_id(&self, tags: u64, tag: u32) -> i32 {
        c!(av_codec_get_id(pointer(tags), tag))
    }

    fn av_stream_set_codec_type(&self, st: AvStream, codec_type: i32) {
        c!(dt_stream_set_codec_type(pointer(st.id), codec_type));
    }

    fn av_stream_set_extradata(&self, st: AvStream, extradata: Vec<u8>, size: i32) {
        c!(dt_stream_set_extradata(
            pointer(st.id),
            extradata.as_ptr(),
            extradata.len(),
            size
        ));
    }

    fn av_stream_set_metadata(&self, st: AvStream, key: &[u8], value: Option<&[u8]>) {
        set_metadata(c!(dt_stream_metadata(pointer(st.id))), key, value);
    }

    fn av_packet_clone(&self, src: &AvPacket) -> Option<AvPacket> {
        let src = to_c_packet(src);
        take_packet(c!(av_packet_clone(&raw const src)))
    }
}

/// The packet of the C, of which only the struct is freed.
fn take_packet(pkt: *mut ffi::AvPacket) -> Option<AvPacket> {
    if pkt.is_null() {
        return None;
    }
    let copy = from_c_packet(borrow::<ffi::AvPacket>(pkt.cast()));
    c!(dt_av_free(pkt.cast()));
    Some(copy)
}
