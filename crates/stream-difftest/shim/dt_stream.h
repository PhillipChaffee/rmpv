// Types shared by the stream shims and mirrored in src/ffi.rs.
#ifndef DT_STREAM_H
#define DT_STREAM_H

#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "stream/stream.h"

// The scalar fields of struct stream.
struct dt_stream_state {
    int64_t pos;
    uint64_t total_unbuffered_read_bytes;
    uint64_t total_stream_seeks;
    int32_t eof;
    int32_t mode;
    int32_t stream_origin;
    // bit 0 streaming, 1 seekable, 2 fast_skip, 3 is_network, 4 is_local_fs,
    // 5 is_directory, 6 is_regular, 7 access_references,
    // 8 allow_partial_read, 9 autoprobed
    int32_t flags;
    // bit 0 fill_buffer, 1 write_buffer, 2 seek, 3 get_size, 4 control,
    // 5 close, 6 buffer, 7 cancel: the pointer is not NULL
    int32_t has;
    int32_t requested_buffer_size;
    uint32_t buf_start;
    uint32_t buf_cur;
    uint32_t buf_end;
    uint32_t buffer_mask;
};

#endif
