//! The handover checkpoint's strict positional decoding, under a separate conservative allocation budget
//! (`crate::charged_decode`, shared with every `world.dat` decode).
use super::super::{Error, Result};
use crate::charged_decode::{Budget, B};
use bincode::Options;
use serde::Deserialize;
pub const WORLD_BYTES: usize = 64 * 1024 * 1024;
const RESIDENT: usize = 128 * 1024 * 1024;
pub(super) fn world(bytes: &[u8]) -> Result<crate::save::WorldSave> {
    if bytes.len() > WORLD_BYTES {
        return Err(Error::Limit("world.dat bytes"));
    }
    let (payload, version) = crate::save_format::split_save_footer(bytes);
    if version != Some(crate::save_format::SAVE_FORMAT_VERSION) {
        return Err(Error::Invalid("exact current save footer"));
    }
    let value: crate::save::WorldSave = binary(payload, RESIDENT - bytes.len())?;
    super::validate_neutral(&value)?;
    Ok(value)
}

/// Native source metadata accepts pretty JSON and known historical field
/// defaults, but never torn-file recovery or a default object on read failure.
pub(super) fn native_metadata(bytes: &[u8]) -> Result<crate::save::WorldMeta> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(Error::Limit("metadata bytes"));
    }
    // Reserve input capacity and serde_json's one scratch buffer before
    // permitting owned field allocations; each can grow to twice length.
    let b = Budget::new(16 * 1024 * 1024 - bytes.len() * 4, Budget::CHECKPOINT);
    let mut d = serde_json::Deserializer::from_slice(bytes);
    let value = crate::save::WorldMeta::deserialize(B { d: &mut d, b: &b })
        .map_err(|_| Error::Invalid("bounded metadata"))?;
    d.end()
        .map_err(|_| Error::Invalid("metadata trailing bytes"))?;
    Ok(value)
}

pub(super) fn metadata(bytes: &[u8]) -> Result<crate::save::WorldMeta> {
    let value = native_metadata(bytes)?;
    // Exact sender codec: unknown fields/default recovery are not authorised.
    let mut check = Compare {
        expected: bytes,
        offset: 0,
    };
    serde_json::to_writer(&mut check, &value)
        .map_err(|_| Error::Invalid("metadata canonical schema"))?;
    if check.offset != bytes.len() {
        return Err(Error::Invalid("metadata canonical length"));
    }
    Ok(value)
}

pub(super) fn binary<T: serde::de::DeserializeOwned + serde::Serialize>(
    payload: &[u8],
    resident: usize,
) -> Result<T> {
    let options = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(payload.len() as u64)
        .reject_trailing_bytes();
    let b = Budget::new(resident, Budget::CHECKPOINT);
    b.borrow_mut()
        .charge::<bincode::Error>(std::mem::size_of::<T>().saturating_mul(2))
        .map_err(|_| Error::Limit("decoded object"))?;
    let mut d = bincode::Deserializer::from_slice(payload, options);
    let value = T::deserialize(B { d: &mut d, b: &b })
        .map_err(|_| Error::Invalid("strict bounded payload"))?;
    if bincode::serialized_size(&value).map_err(|_| Error::Invalid("encoded size"))?
        != payload.len() as u64
    {
        return Err(Error::Invalid("payload trailing bytes"));
    }
    Ok(value)
}
pub(super) fn sidecar(bytes: &[u8]) -> Result<()> {
    if bytes.len() > 65536 {
        return Err(Error::Limit("sidecar bytes"));
    }
    use crate::joiner_save::{JoinerSave, JoinerSaveV2, JoinerSeedOffhand};
    // The two seed layouts (`joiner_save::is_seed`): v2, and the seed of a
    // seat whose off-hand holds an item. Anything else is refused.
    let saved = match bytes.first() {
        Some(&2) => JoinerSave::from_v2(binary::<JoinerSaveV2>(bytes, 2 * 1024 * 1024)?),
        Some(&crate::joiner_save::SEED_OFFHAND) => JoinerSave::from_seed_offhand(
            binary::<JoinerSeedOffhand>(bytes, 2 * 1024 * 1024)?,
        )
        .map_err(|_| Error::Invalid("actual checkpoint off-hand seed"))?,
        _ => {
            return Err(Error::Invalid(
                "checkpoint sidecar must be an immutable seed",
            ));
        }
    };
    JoinerSave::decode(bytes).map_err(|_| Error::Invalid("sidecar validation"))?;
    saved
        .window()
        .map_err(|_| Error::Invalid("actual checkpoint sidecar v2"))?;
    Ok(())
}

struct Compare<'a> {
    expected: &'a [u8],
    offset: usize,
}
impl std::io::Write for Compare<'_> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let end = self
            .offset
            .checked_add(b.len())
            .ok_or_else(|| std::io::Error::other("length"))?;
        if self.expected.get(self.offset..end) != Some(b) {
            return Err(std::io::Error::other("noncanonical"));
        }
        self.offset = end;
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
