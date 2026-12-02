//! S11b G1 (hazard H3, S11-11) — a bincode decode that really stops at its limit.
//!
//! bincode 1.3.3's `Options::deserialize(&[u8])` replaces any configured limit with none
//! (`internal::deserialize_seed` wraps the options in `Infinite`), so `with_limit(..).deserialize(bytes)`
//! bounds nothing. Reading through the options' reader (`deserialize_from`) keeps the limit. [`decode`] is that
//! read, in the layout `bincode::serialize` writes (fixed-width integers, little endian), so the bytes are
//! the same as before. The other bounded-bincode copies (protocol, plan store, joiner saves, handover wire…)
//! can move here later.

use serde::de::DeserializeOwned;

/// What follows the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)] // `Reject` is for the copies that move here later.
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

#[cfg(test)]
mod tests {
    use super::*;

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
