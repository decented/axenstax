//! S11b G3b (hazard F1, helper H4) — who a window, a draft or a request belongs to: the seat's persona and,
//! for seat 0 (the seat that signs in), the sign-in generation it was opened under. Two stamps are equal only
//! when both match, so a quick A -> signed out -> A (no frame in between seeing the sign-out) is a change: a
//! persona-only compare would let it pass. Every other local seat plays as no persona and has no generation.

/// One seat's owner and sign-in, as one value to keep beside what was opened and compare at use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    persona: Option<[u8; 32]>,
    sign_in: u64,
}

impl Stamp {
    /// Seat `seat` as `persona` under sign-in generation `sign_in` (kept for seat 0 only).
    pub fn of(seat: usize, persona: Option<[u8; 32]>, sign_in: u64) -> Stamp {
        Stamp { persona, sign_in: if seat == 0 { sign_in } else { 0 } }
    }

    /// Seat `seat` now: seat 0 is the persona signed in ([`crate::save::current_owner_pubkey`]) under the
    /// sign-in generation now ([`sign_in_now`]); another seat is no persona.
    pub fn now(seat: usize) -> Stamp {
        let persona = if seat == 0 { owner_now() } else { None };
        Stamp::of(seat, persona, sign_in_now())
    }
}

/// The persona signed in on this machine now, x-only.
fn owner_now() -> Option<[u8; 32]> {
    let hex_key = crate::save::current_owner_pubkey()?;
    let mut key = [0u8; 32];
    hex::decode_to_slice(hex_key, &mut key).ok()?;
    Some(key)
}

#[cfg(test)]
thread_local! {
    /// Tests: the sign-in generation this thread sees (the real one is shared by every test thread).
    static SIGN_IN: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Tests: this thread sees sign-in generation `generation` until the guard is dropped.
#[cfg(test)]
pub(crate) fn sign_in_as(generation: u64) -> SignInGuard {
    SignInGuard(SIGN_IN.with(|s| s.replace(Some(generation))))
}

/// Tests: [`sign_in_as`]'s guard; dropping it restores what the thread saw before.
#[cfg(test)]
pub(crate) struct SignInGuard(Option<u64>);

#[cfg(test)]
impl Drop for SignInGuard {
    fn drop(&mut self) {
        SIGN_IN.with(|s| s.set(self.0));
    }
}

/// The sign-in generation now (`native_signer::generation`; the web build signs nobody in, so it is 0 there).
pub fn sign_in_now() -> u64 {
    #[cfg(test)]
    if let Some(generation) = SIGN_IN.with(std::cell::Cell::get) {
        return generation;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::signet::native_signer::generation()
    }
    #[cfg(target_arch = "wasm32")]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seat 0: the same persona under another sign-in is another stamp; another seat has no generation.
    #[test]
    fn a_stamp_is_the_persona_and_the_sign_in() {
        let a = Some([1u8; 32]);
        assert_eq!(Stamp::of(0, a, 5), Stamp::of(0, a, 5));
        assert_ne!(Stamp::of(0, a, 5), Stamp::of(0, a, 7), "A, signed out, A again");
        assert_ne!(Stamp::of(0, a, 5), Stamp::of(0, Some([2u8; 32]), 5), "another persona");
        assert_eq!(Stamp::of(1, None, 5), Stamp::of(1, None, 7), "seat 1 signs nobody in");
        let _g = sign_in_as(9);
        assert_eq!(Stamp::now(1), Stamp::of(1, None, 0));
        assert_eq!(sign_in_now(), 9);
    }
}
