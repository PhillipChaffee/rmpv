//! Files on disk for the backends that read them: a directory per test
//! process with sample files, and directories a test makes for itself.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use rmpv_misc_difftest::input::Rng;

/// A directory under the system's temporary directory, removed with the
/// value.
pub(crate) struct TempDir(pub(crate) PathBuf);

impl TempDir {
    /// A new, empty directory whose name ends in `name`.
    pub(crate) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rmpv-dt-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        Self(dir)
    }

    /// The path of `name` in the directory, as bytes.
    pub(crate) fn path(&self, name: &str) -> Vec<u8> {
        path_bytes(&self.0.join(name))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The bytes of a path of this test, which is UTF-8.
pub(crate) fn path_bytes(path: &Path) -> Vec<u8> {
    path.to_str().expect("a UTF-8 path").as_bytes().to_vec()
}

/// The bytes of the sample file of `len` bytes.
pub(crate) fn sample_bytes(len: usize) -> Vec<u8> {
    let mut rng = Rng(0x5f11e ^ len as u64);
    let mut out: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
    // Text at the start of some, for the calls that look for a byte order
    // mark.
    if len.is_multiple_of(3) && len >= 3 {
        out[..3].copy_from_slice(b"\xef\xbb\xbf");
    }
    out
}

/// The lengths of the sample files: around the buffer sizes of the tests.
pub(crate) const SAMPLE_LENS: [usize; 9] = [0, 1, 17, 300, 4095, 4096, 5000, 20_001, 140_000];

/// The directory of the sample files, `sample-<len>` each. It lives until
/// the process ends; the next run removes what this one left.
pub(crate) fn samples() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join("rmpv-dt-samples");
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        for len in SAMPLE_LENS {
            let path = dir.join(format!("sample-{len}"));
            let want = sample_bytes(len);
            if std::fs::read(&path).ok().as_ref() != Some(&want) {
                std::fs::write(&path, want).expect("a sample file");
            }
        }
        dir
    })
}

/// The path of a sample file, and its length.
pub(crate) fn sample(rng: &mut Rng) -> (Vec<u8>, usize) {
    let len = rng.pick(&SAMPLE_LENS);
    (path_bytes(&samples().join(format!("sample-{len}"))), len)
}

/// `path` with some of its bytes written as `%XX`, as a `file://` URL may
/// have them.
pub(crate) fn escaped(rng: &mut Rng, path: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for &b in path {
        if rng.chance(6) {
            let hex = if rng.chance(2) {
                format!("%{b:02x}")
            } else {
                format!("%{b:02X}")
            };
            out.extend_from_slice(hex.as_bytes());
        } else {
            out.push(b);
        }
    }
    out
}
