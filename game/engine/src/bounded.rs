//! S11b G1 (hazard H3, S11-11) — a bincode decode that really stops at its limit.
//!
//! bincode 1.3.3's `Options::deserialize(&[u8])` replaces any configured limit with none
//! (`internal::deserialize_seed` wraps the options in `Infinite`), so `with_limit(..).deserialize(bytes)`
//! bounds nothing. Reading through the options' reader (`deserialize_from`) keeps the limit. [`decode`] is that
//! read, in the layout `bincode::serialize` writes (fixed-width integers, little endian), so the bytes are
//! the same as before.
//!
//! S11b G3b (H3 rollout) — every bounded bincode decode of untrusted bytes goes through [`decode`] (packets,
//! Plan files, the Plan store, kept bodies, joiner saves, the handover wire, progression records), and every
//! bounded file read through [`read_file`]. `tests::no_limited_slice_decode_outside_this_module` fails the
//! build on a new `with_limit(..)` slice decode elsewhere.

use serde::de::DeserializeOwned;

/// What follows the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Trailing {
    /// Bytes after the value are an error.
    Reject,
    /// Bytes after the value are ignored.
    Allow,
}

/// `bytes` decoded as `T` in `bincode::serialize`'s layout, reading at most `max` bytes.
pub(crate) fn decode<T: DeserializeOwned>(bytes: &[u8], max: u64, trailing: Trailing) -> bincode::Result<T> {
    use bincode::Options as _;
    let mut rest = bytes;
    let value = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .allow_trailing_bytes()
        .with_limit(max)
        .deserialize_from(&mut rest)?;
    if trailing == Trailing::Reject && !rest.is_empty() {
        return Err(Box::new(bincode::ErrorKind::Custom("trailing bytes after the value".into())));
    }
    Ok(value)
}

/// The file at `path` if it is there (`None`: missing), read only when it is at most `max` bytes: the size is
/// checked before the read, and the read stops one byte past the bound. Past the bound is an error of kind
/// [`std::io::ErrorKind::FileTooLarge`].
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_file(path: &std::path::Path, max: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read as _;
    let f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let too_large = || std::io::Error::new(std::io::ErrorKind::FileTooLarge, "a file past its read bound");
    if f.metadata()?.len() > max {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    f.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(too_large());
    }
    Ok(Some(bytes))
}

/// [`read_file`] for a file that must be a plain file, never waited on: a link, a FIFO, a device or a folder
/// at `path` is refused before it is opened (opening a FIFO waits for a writer), the Unix open neither follows
/// a link nor waits (`O_NOFOLLOW | O_NONBLOCK`), and what was opened is checked again. Missing is `None`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn read_regular_file(path: &std::path::Path, max: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read as _;
    let not_plain = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a plain file");
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Err(not_plain()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let f = match options.open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let meta = f.metadata()?;
    if !meta.is_file() {
        return Err(not_plain());
    }
    let too_large = || std::io::Error::new(std::io::ErrorKind::FileTooLarge, "a file past its read bound");
    if meta.len() > max {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    f.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(too_large());
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing file is `None`; at the bound it reads; one byte past it is `FileTooLarge`.
    #[test]
    fn a_file_is_read_only_within_its_bound() {
        let dir = std::env::temp_dir().join(format!("axenstax-bounded-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f");
        assert!(read_file(&path, 4).unwrap().is_none(), "missing");
        std::fs::write(&path, b"1234").unwrap();
        assert_eq!(read_file(&path, 4).unwrap().as_deref(), Some(&b"1234"[..]));
        assert_eq!(read_file(&path, 3).unwrap_err().kind(), std::io::ErrorKind::FileTooLarge);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H3 guard — no bincode slice decode with a configured limit outside this module: bincode 1.3's
    /// `Options::deserialize(&[u8])` drops the limit. A `with_limit(` in a file that also calls `.deserialize(`
    /// on options is refused unless the file is listed here with the reader-path decode it really uses
    /// (`deserialize_from`, or `Deserializer::from_slice`, which keep the limit).
    #[test]
    fn no_limited_slice_decode_outside_this_module() {
        // Files whose limited decode keeps its limit: a reader (`deserialize_from`) or a slice deserializer
        // built with the options (`Deserializer::from_slice`), never `Options::deserialize(&[u8])`.
        const KEEPS_THE_LIMIT: &[&str] = &["save.rs", "handover/checkpoint/bounded_decode.rs"];
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if path.extension().is_none_or(|e| e != "rs") {
                    continue;
                }
                let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                if rel == "bounded.rs" || KEEPS_THE_LIMIT.contains(&rel.as_str()) {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                // Code only: `//` comments are skipped line by line.
                let code: String = text
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("//"))
                    .collect::<Vec<_>>()
                    .join("\n");
                if code.contains(".with_limit(") {
                    offenders.push(rel);
                }
            }
        }
        offenders.sort();
        assert!(
            offenders.is_empty(),
            "bincode options with a limit outside bounded.rs (the slice decode ignores it): decode through \
             `bounded::decode` instead: {offenders:?}"
        );
    }

    /// Past the limit is refused (where the slice decode with the same limit is not); within it, what
    /// `bincode::serialize` wrote comes back; trailing bytes as asked.
    #[test]
    fn the_limit_is_kept_and_the_layout_is_bincodes() {
        let v: Vec<u64> = (0..1000).collect();
        let bytes = bincode::serialize(&v).unwrap();
        assert!(decode::<Vec<u64>>(&bytes, bytes.len() as u64 - 1, Trailing::Allow).is_err(), "one byte past the limit");
        {
            use bincode::Options as _;
            let slice: Vec<u64> = bincode::DefaultOptions::new()
                .with_fixint_encoding()
                .allow_trailing_bytes()
                .with_limit(bytes.len() as u64 - 1)
                .deserialize(&bytes)
                .expect("bincode 1.3's slice decode ignores the limit (why this module exists)");
            assert_eq!(slice, v);
        }
        assert_eq!(decode::<Vec<u64>>(&bytes, bytes.len() as u64, Trailing::Reject).unwrap(), v, "round trip");
        let mut longer = bytes.clone();
        longer.push(7);
        assert_eq!(decode::<Vec<u64>>(&longer, longer.len() as u64, Trailing::Allow).unwrap(), v);
        assert!(decode::<Vec<u64>>(&longer, longer.len() as u64, Trailing::Reject).is_err());
    }
}
