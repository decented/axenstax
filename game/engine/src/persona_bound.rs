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

    /// Tier 3 S9-3 (plan §3, review B1) — seat `seat` now, with the persona and the sign-in generation taken
    /// from ONE read of the publication (`native_signer::binding_at`, one read lock over both), so a sign-in
    /// published between two reads can never pair A's key with B's generation (which [`Stamp::now`], two reads,
    /// could). Also the persona's key bytes, for a caller that names it (`works::keys::local`). Seat 0 only has
    /// a persona; the web build signs nobody in (`(generation 0, None)`). Tests: a thread's [`bound_as`]
    /// binding, else its [`sign_in_as`] generation with no persona, else the game's publication.
    pub fn at(seat: usize) -> (Stamp, Option<[u8; 32]>) {
        #[cfg(test)]
        if let Some((generation, persona)) = TEST_BINDING.with(std::cell::Cell::get) {
            let persona = if seat == 0 { persona } else { None };
            return (Stamp::of(seat, persona, generation), persona);
        }
        #[cfg(test)]
        if let Some(generation) = SIGN_IN.with(std::cell::Cell::get) {
            return (Stamp::of(seat, None, generation), None);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            Stamp::at_on(&crate::signet::native_signer::NATIVE_OWNER, seat)
        }
        #[cfg(target_arch = "wasm32")]
        {
            (Stamp::of(seat, None, 0), None)
        }
    }

    /// [`Stamp::at`] on `publication`: one `binding_at` read, nothing else.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn at_on(publication: &crate::signet::native_signer::Publication, seat: usize) -> (Stamp, Option<[u8; 32]>) {
        let (generation, binding) = publication.binding_at();
        // A test may publish here: what was read above is one consistent pair whatever it publishes.
        #[cfg(test)]
        publication.test_point(STAMP_AT_POINT);
        let persona = if seat == 0 { proven_persona(binding.as_ref()) } else { None };
        (Stamp::of(seat, persona, generation), persona)
    }

    /// The sign-in generation this stamp was taken under (0 for a seat other than 0).
    pub fn sign_in(&self) -> u64 {
        self.sign_in
    }

    /// The persona this stamp was taken as.
    pub fn persona(&self) -> Option<[u8; 32]> {
        self.persona
    }
}

/// The test point [`Stamp::at_on`] passes right after its one read.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) const STAMP_AT_POINT: &str = "persona_bound::Stamp::at";

/// Why a check-then-commit did not commit: the seat's sign-in changed since the stamp it holds was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignInChanged;

/// Tier 3 S9-3 (plan §3) — commit `commit` for seat `seat` under `stamp`. Seat 0 commits inside
/// `native_signer::commit_if_current` with the stamp's generation (no sign-in, sign-out or re-pairing is
/// published between the check and the commit) and hands `commit` the persona from the binding THAT call
/// checked, never another read; a binding whose key is not the stamp's is refused too. Every other seat has no
/// persona and no generation: `commit` runs with `None`. `commit` must not read the sign-in. `what` names the
/// commit for the log and the test hooks. Tests on a [`bound_as`] thread check against that binding, and run the
/// thread's [`before_commit`] hook first.
pub fn commit_at<T>(
    seat: usize,
    stamp: Stamp,
    what: &'static str,
    commit: impl FnOnce(Option<[u8; 32]>) -> T,
) -> Result<T, SignInChanged> {
    if seat != 0 {
        return Ok(commit(None));
    }
    #[cfg(test)]
    {
        if let Some(hook) = BEFORE_COMMIT.with(|h| h.borrow_mut().take()) {
            hook();
        }
        if let Some((generation, persona)) = TEST_BINDING.with(std::cell::Cell::get) {
            if generation != stamp.sign_in || persona != stamp.persona {
                return Err(SignInChanged);
            }
            return Ok(commit(persona));
        }
        if let Some(generation) = SIGN_IN.with(std::cell::Cell::get) {
            if generation != stamp.sign_in || stamp.persona.is_some() {
                return Err(SignInChanged);
            }
            return Ok(commit(None));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        commit_at_on(&crate::signet::native_signer::NATIVE_OWNER, stamp, what, commit)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = what;
        if stamp.sign_in != 0 || stamp.persona.is_some() {
            return Err(SignInChanged);
        }
        Ok(commit(None))
    }
}

/// Tier 3 S9-3 fix round (review blocker) — the persona a published binding names, for anything written into
/// field 69: its key only when the signer proved it in this process (`Provenance::proven`: a live QR pairing or a
/// challenge answered). An offline cached identity (`Provenance::OfflineCache`, published at startup with no
/// signer asked) and a pasted pairing on a machine with no admin (`Provenance::Open`) are no persona here: the
/// seat plays as the home credit, so neither can bind `home_as` or be named in a deed.
#[cfg(not(target_arch = "wasm32"))]
pub fn proven_persona(binding: Option<&crate::signet::native_signer::Binding>) -> Option<[u8; 32]> {
    binding.filter(|b| b.provenance.proven()).and_then(crate::signet::native_signer::Binding::owner_bytes)
}

/// [`commit_at`] for seat 0 on `publication`: `commit` runs inside `Publication::commit_if_current` under the
/// stamp's generation, handed the persona the binding checked there proves ([`proven_persona`]); a binding whose
/// proven persona is not the stamp's is refused.
#[cfg(not(target_arch = "wasm32"))]
pub fn commit_at_on<T>(
    publication: &crate::signet::native_signer::Publication,
    stamp: Stamp,
    what: &'static str,
    commit: impl FnOnce(Option<[u8; 32]>) -> T,
) -> Result<T, SignInChanged> {
    let checked = publication.commit_if_current(what, stamp.sign_in, |binding| {
        let persona = proven_persona(binding);
        (persona == stamp.persona).then(|| commit(persona))
    });
    match checked {
        Ok(Some(t)) => Ok(t),
        _ => Err(SignInChanged),
    }
}

#[cfg(test)]
thread_local! {
    /// Tests: the binding this thread sees, `(generation, persona)` ([`bound_as`]).
    static TEST_BINDING: std::cell::Cell<Option<(u64, Option<[u8; 32]>)>> = const { std::cell::Cell::new(None) };
    /// Tests: run once at the entry of this thread's next seat-0 [`commit_at`] (a sign-in change between a check
    /// and its commit).
    static BEFORE_COMMIT: std::cell::RefCell<Option<Box<dyn FnOnce()>>> = const { std::cell::RefCell::new(None) };
}

/// Tests: this thread's [`Stamp::at`] and [`commit_at`] see `persona` signed in under `generation` until the
/// guard is dropped (`None`: signed out under that generation).
#[cfg(test)]
pub(crate) fn bound_as(generation: u64, persona: Option<[u8; 32]>) -> BoundAs {
    BoundAs(TEST_BINDING.with(|b| b.replace(Some((generation, persona)))))
}

/// Tests: move this thread's binding on (a sign-in, a sign-out) without a new guard.
#[cfg(test)]
pub(crate) fn rebind(generation: u64, persona: Option<[u8; 32]>) {
    TEST_BINDING.with(|b| b.set(Some((generation, persona))));
}

/// Tests: run `hook` at the entry of this thread's next seat-0 [`commit_at`].
#[cfg(test)]
pub(crate) fn before_commit(hook: impl FnOnce() + 'static) {
    BEFORE_COMMIT.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

/// Tests: [`bound_as`]'s guard; dropping it restores what the thread saw before.
#[cfg(test)]
pub(crate) struct BoundAs(Option<(u64, Option<[u8; 32]>)>);

#[cfg(test)]
impl Drop for BoundAs {
    fn drop(&mut self) {
        TEST_BINDING.with(|b| b.set(self.0));
        BEFORE_COMMIT.with(|h| h.borrow_mut().take());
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

    /// Tier 3 S9-3 (plan §3, review B1) — `Stamp::at` takes the persona and the generation from one read: a
    /// sign-in published right after that read (the test point) cannot pair A's key with B's generation. The next
    /// read sees B whole.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn stamp_at_takes_persona_and_generation_from_one_read() {
        use crate::signet::native_signer::{Binding, Provenance, Publication};
        static P: Publication = Publication::new();
        let key = |k: &nostr::Keys| (k.public_key().to_hex(), k.public_key().to_bytes());
        let (a_hex, a) = key(&nostr::Keys::generate());
        let (b_hex, b) = key(&nostr::Keys::generate());
        let bind = |owner: String| Binding { owner, session: None, provenance: Provenance::Challenged };
        P.publish(bind(a_hex));
        let gen_a = P.generation();
        P.before_commit_for_test(STAMP_AT_POINT, move || P.publish(bind(b_hex)));
        let (stamp, persona) = Stamp::at_on(&P, 0);
        assert_eq!((stamp, persona), (Stamp::of(0, Some(a), gen_a), Some(a)), "A under A's generation");
        let (now, persona) = Stamp::at_on(&P, 0);
        assert_eq!((now, persona), (Stamp::of(0, Some(b), gen_a + 1), Some(b)), "then B under B's");
        assert_ne!(stamp, now);
        assert_eq!(Stamp::at_on(&P, 1), (Stamp::of(1, None, 0), None), "seat 1 has no persona");
    }

    /// Tier 3 S9-3 fix round (review blocker) — through a real `Publication`: an offline cached identity is no
    /// persona at seat 0 (its stamp and its commit both hand `None`, so it plays as the home credit); the same key
    /// proven by a challenge is the persona; a pasted open pairing is none either.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn only_a_proven_binding_is_a_persona_to_the_stamp_and_the_commit() {
        use crate::signet::native_signer::{Binding, Provenance, Publication};
        static P: Publication = Publication::new();
        let keys = nostr::Keys::generate();
        let (hex_a, a) = (keys.public_key().to_hex(), keys.public_key().to_bytes());
        let bind = |provenance| Binding { owner: hex_a.clone(), session: None, provenance };
        for unproven in [Provenance::OfflineCache, Provenance::Open] {
            P.publish(bind(unproven));
            let (stamp, persona) = Stamp::at_on(&P, 0);
            assert_eq!(persona, None, "{unproven:?}: no persona");
            assert_eq!(stamp, Stamp::of(0, None, P.generation()));
            assert_eq!(commit_at_on(&P, stamp, "t", |p| p), Ok(None), "{unproven:?}: the commit is handed none");
        }
        for proven in [Provenance::Challenged, Provenance::LiveQr] {
            P.publish(bind(proven));
            let (stamp, persona) = Stamp::at_on(&P, 0);
            assert_eq!(persona, Some(a), "{proven:?}: the persona");
            assert_eq!(commit_at_on(&P, stamp, "t", |p| p), Ok(Some(a)));
        }
        // A stamp taken under the cached identity does not commit once the same key is proven (a new generation).
        P.publish(bind(Provenance::OfflineCache));
        let (cached, _) = Stamp::at_on(&P, 0);
        P.publish(bind(Provenance::Challenged));
        assert_eq!(commit_at_on(&P, cached, "t", |p| p), Err(SignInChanged));
    }

    /// A seat-0 commit runs under the stamp's sign-in and hands the closure that binding's persona; a changed one is
    /// refused before the closure runs. Seat 1 commits with no persona and no check.
    #[test]
    fn commit_at_checks_seat_0_and_hands_the_bindings_persona() {
        let _g = bound_as(3, Some([5; 32]));
        let (stamp, _) = Stamp::at(0);
        assert_eq!(commit_at(0, stamp, "t", |p| p), Ok(Some([5; 32])));
        before_commit(|| rebind(4, Some([5; 32])));
        assert_eq!(commit_at(0, stamp, "t", |_| ()), Err(SignInChanged), "the same persona signed in again");
        assert_eq!(commit_at(1, stamp, "t", |p| p), Ok(None));
    }
}
