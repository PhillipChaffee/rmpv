//! Opening streams: `stream_create_with_args` and what it calls, with the
//! backends' open functions.

use rmpv_stream::stream::STREAM_ORIGIN_DIRECT;
use rmpv_stream_difftest::harness::{Env, Special, assert_same, close, open};

#[test]
fn smoke() {
    let env = Env::new(8192, false, true, true);
    env.assert_same_logs("new");
    for url in [&b"memory://hello"[..], b"hex://0011ff", b"hex://zz", b"null://", b"slice://1-3@memory://hello"] {
        let (_ret, pair, _) = open(&env, None, url, STREAM_ORIGIN_DIRECT, -1, Special::None);
        env.assert_same_logs("open");
        if let Some(pair) = pair {
            assert_same(pair.c, &pair.r, "open");
            close(pair);
        }
        env.assert_same_logs("close");
    }
}
