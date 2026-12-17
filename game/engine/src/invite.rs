//! The `axenstax://invite/2` link a host mints for one world, and its QR form.
//!
//! Pure: no I/O, no clock of its own — `parse` is handed `now` so expiry is
//! testable. Spec: `docs/superpowers/specs/2026-09-06-online-play-by-contact-design.md`
//! §3.1.
//!
//! Native-gated even though nothing here needs a native API: the web build is
//! the anonymous local taster (CLAUDE.md red lines 1 and 4), so the whole
//! online-play surface stays out of its bundle. `tools/smoke/forbidden-symbol.mjs`
//! greps the wasm bundle for `axenstax://invite/` to prove it.
#![cfg(not(target_arch = "wasm32"))]

pub const INVITE_VERSION: u32 = 2;
/// A minted invite is good for 48 hours. Minting a fresh one retires the old
/// bearer for anyone it has not already admitted.
pub const DEFAULT_INVITE_TTL_SECS: u64 = 48 * 3600;
/// More than this many relays in one link is a sign of a mangled paste, not a
/// well-connected host.
pub const MAX_RELAYS: usize = 8;
pub const BEARER_LEN: usize = 16;

const SCHEME: &str = "axenstax://invite/";

/// One host's standing invitation to one world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    /// The host's Signet persona, as an npub — never hex
    /// ([[feedback_npub_only_display]]).
    pub host_persona: String,
    /// The host's runtime pubkey (x-only). Hex on the wire; this is the key the
    /// joiner NIP-44-seals its offer to.
    pub host_runtime: [u8; 32],
    /// Relays to publish the offer on. Every entry must be `wss://`.
    pub relays: Vec<String>,
    /// The 16-byte bearer. It lets one person into this hosted world: the first
    /// persona admitted with it owns it and may reconnect with it until
    /// `expires_at`, and any other persona presenting it gets the same silence
    /// as someone with no invite. It lasts this hosting session, grants nothing
    /// in any other, and makes nobody a contact (`online_admission::admit`).
    pub bearer: [u8; BEARER_LEN],
    pub expires_at: u64,
    pub world_name: String,
    /// The host persona's attestation of `host_runtime` (kind 30420, `role=player`), carried in
    /// the link's `a=` as its times and signature only and rebuilt by [`Invite::parse`], which
    /// refuses a link whose `a=` does not check: signed by `host_persona`, naming `host_runtime`,
    /// valid now. It binds the key the joiner seals its offer to to the persona it means to call
    /// (2026-12 security review): without it, anyone could put their own key beside a friend's
    /// npub and be told the joiner's npub and addresses. `None` for a link from an older build;
    /// such a link is called only when the book already knows that runtime for the persona
    /// ([`Invite::runtime_is_bound`]).
    pub attestation: Option<nostr::Event>,
}

/// What the player sees when an invite link cannot show that its key is the host's. Only a link with no
/// (readable) attestation gets here, and only an older host writes one (0.7.0 and before), so the cure is the
/// host updating, not a fresh link from the same build (the final security review, L4).
pub const UNBOUND_INVITE: &str =
    "This invite is from an older version of the game. Ask the host to update and send a new one.";

/// Every way a pasted link can be wrong. Distinct variants so the UI can say
/// something specific ("that invite has expired") instead of "bad link".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InviteError {
    BadScheme(String),
    BadVersion(String),
    MissingField(&'static str),
    BadField(&'static str),
    Expired { expires_at: u64, now: u64 },
    RelayNotWss(String),
    TooManyRelays(usize),
}

impl std::fmt::Display for InviteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InviteError::BadScheme(s) => write!(f, "that isn't an Axe'n'Stax invite link ({s})"),
            InviteError::BadVersion(v) => {
                write!(f, "that invite was made by a different version ({v})")
            }
            InviteError::MissingField(k) => write!(f, "the invite link is missing '{k}'"),
            InviteError::BadField(k) => write!(f, "the invite link's '{k}' is malformed"),
            InviteError::Expired { .. } => {
                write!(f, "that invite has expired — ask for a fresh one")
            }
            InviteError::RelayNotWss(r) => write!(f, "relay '{r}' isn't a wss:// address"),
            InviteError::TooManyRelays(n) => write!(f, "that invite lists too many relays ({n})"),
        }
    }
}

/// Percent-encode everything outside the RFC 3986 unreserved set. Hand-rolled
/// because the tree carries no URL crate and this is a dozen lines.
fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Inverse of [`pct_encode`]. A malformed escape yields `None` rather than
/// silently dropping bytes.
fn pct_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

impl Invite {
    /// Render the link. The same string is what `menu::draw_qr` renders as a QR.
    pub fn to_link(&self) -> String {
        let mut s = format!(
            "{SCHEME}{INVITE_VERSION}?h={}&k={}",
            pct_encode(&self.host_persona),
            hex::encode(self.host_runtime),
        );
        for r in &self.relays {
            s.push_str("&r=");
            s.push_str(&pct_encode(r));
        }
        s.push_str(&format!(
            "&b={}&x={}&w={}",
            hex::encode(self.bearer),
            self.expires_at,
            pct_encode(&self.world_name),
        ));
        if let Some(ev) = self.attestation.as_ref() {
            match compact_attestation(ev) {
                Some(a) => {
                    s.push_str("&a=");
                    s.push_str(&a);
                }
                None => log::warn!("invite: this install's attestation cannot be written in a link; the link goes without it"),
            }
        }
        s
    }

    /// Whether the link's runtime key is shown to be the host persona's: by the attestation the
    /// link carries (checked when it was parsed), or, for a link without one, by the runtime this
    /// player's book learned for that persona from an earlier verified call. Nothing about the
    /// player is sent to a key that is neither.
    pub fn runtime_is_bound(&self, book: &[crate::contacts::Contact]) -> bool {
        if self.attestation.is_some() {
            return true;
        }
        let Ok(host) = nostr::PublicKey::parse(&self.host_persona) else { return false };
        crate::contacts::find(book, &host.to_bytes()).and_then(|c| c.runtime_pubkey) == Some(self.host_runtime)
    }

    /// Parse a pasted link. `now` is unix seconds — injected so expiry is a
    /// pure decision the tests can pin.
    pub fn parse(s: &str, now: u64) -> Result<Invite, InviteError> {
        if s.len() > 32 * 1024 { return Err(InviteError::BadField("link size")); }
        let s = s.trim();
        let rest = s
            .strip_prefix(SCHEME)
            .ok_or_else(|| InviteError::BadScheme(s.to_string()))?;
        let (version, query) = rest
            .split_once('?')
            .ok_or_else(|| InviteError::BadScheme(s.to_string()))?;
        if version != INVITE_VERSION.to_string() {
            return Err(InviteError::BadVersion(version.to_string()));
        }

        let mut host_persona: Option<String> = None;
        let mut runtime_hex: Option<String> = None;
        let mut relays: Vec<String> = Vec::new();
        let mut bearer_hex: Option<String> = None;
        let mut expires_at: Option<u64> = None;
        let mut world_name = String::new();
        let mut attestation_field: Option<String> = None;
        let mut security_fields = std::collections::BTreeSet::new();

        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let scalar = match k { "h" => Some("h"), "k" => Some("k"), "b" => Some("b"), "x" => Some("x"), "a" => Some("a"), _ => None };
            if let Some(scalar) = scalar && !security_fields.insert(scalar) {
                return Err(InviteError::BadField(scalar));
            }
            match k {
                "h" => host_persona = pct_decode(v),
                "k" => runtime_hex = Some(v.to_string()),
                "r" => relays.push(pct_decode(v).ok_or(InviteError::BadField("r"))?),
                "b" => bearer_hex = Some(v.to_string()),
                "x" => expires_at = v.parse::<u64>().ok(),
                "w" => world_name = pct_decode(v).ok_or(InviteError::BadField("w"))?,
                "a" => attestation_field = Some(v.to_string()),
                // Unknown parameters are ignored, so a future version can add
                // one without breaking this parser.
                _ => {}
            }
        }

        let host_persona = host_persona.ok_or(InviteError::MissingField("h"))?;
        let runtime_hex = runtime_hex.ok_or(InviteError::MissingField("k"))?;
        let bearer_hex = bearer_hex.ok_or(InviteError::MissingField("b"))?;
        let expires_at = expires_at.ok_or(InviteError::MissingField("x"))?;

        if relays.len() > MAX_RELAYS {
            return Err(InviteError::TooManyRelays(relays.len()));
        }
        if let Some(bad) = relays.iter().find(|r| crate::handover::context::validate_relay(r).is_err()) {
            return Err(InviteError::RelayNotWss(bad.clone()));
        }

        let host_runtime: [u8; 32] = hex::decode(&runtime_hex)
            .ok()
            .and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok())
            .ok_or(InviteError::BadField("k"))?;
        let bearer: [u8; BEARER_LEN] = hex::decode(&bearer_hex)
            .ok()
            .and_then(|b| <[u8; BEARER_LEN]>::try_from(b.as_slice()).ok())
            .ok_or(InviteError::BadField("b"))?;

        if now > expires_at {
            return Err(InviteError::Expired { expires_at, now });
        }
        crate::handover::context::RootContext::new(host_runtime, &host_persona, expires_at, &relays, now)
            .map_err(|_| InviteError::BadField("root context"))?;
        // Fix round 2 (R1-L5): an `a=` that does not check (a host on a build with other attestation tags, a
        // swapped key, a forged or lapsed attestation) counts as absent, so the runtime key is then called only
        // when this player's book already holds it (`runtime_is_bound`). No weaker: anyone can strip `a=`.
        let attestation = attestation_field.and_then(|a| {
            let checked = checked_attestation(&a, &host_persona, &host_runtime, now);
            if checked.is_none() {
                log::info!("invite: the link's attestation does not check; the runtime key must be known already");
            }
            checked
        });

        Ok(Invite {
            host_persona,
            host_runtime,
            relays,
            bearer,
            expires_at,
            world_name,
            attestation,
        })
    }
}

/// A player attestation rebuilt from its compact parts: the event [`crate::runtime_identity`]
/// mints, by `host` over `runtime`, with these times, carrying `sig`. `None` if the signature
/// does not check over the rebuilt event.
fn rebuilt_attestation(
    host: nostr::PublicKey,
    runtime: &nostr::PublicKey,
    created_at: u64,
    from: u64,
    until: u64,
    sig: nostr::secp256k1::schnorr::Signature,
) -> Option<nostr::Event> {
    let tags = crate::runtime_identity::player_attestation_tags(runtime, from, until).ok()?;
    use crate::server_identity::attestation::ATTESTATION_KIND;
    use nostr::Kind;
    nostr::EventBuilder::new(Kind::Custom(ATTESTATION_KIND), "")
        .tags(tags)
        .custom_created_at(nostr::Timestamp::from(created_at))
        .build(host)
        .add_signature(sig)
        .ok()
}

/// The first value of the tag `name`, as a number.
fn tag_u64(ev: &nostr::Event, name: &str) -> Option<u64> {
    ev.tags.iter().find_map(|t| {
        let s = t.as_slice();
        (s.len() >= 2 && s[0] == name).then(|| s[1].parse().ok()).flatten()
    })
}

/// `ev` in the link's compact form `<created_at>.<valid_from>.<valid_until>.<signature hex>`, if
/// the event is exactly what [`rebuilt_attestation`] makes from those parts (it is, for every
/// attestation this game mints).
fn compact_attestation(ev: &nostr::Event) -> Option<String> {
    let runtime = crate::server_identity::attestation::parse_server_pubkey(ev)?;
    let (from, until) = (tag_u64(ev, "valid_from")?, tag_u64(ev, "valid_until")?);
    let created_at = ev.created_at.as_secs();
    let rebuilt = rebuilt_attestation(ev.pubkey, &runtime, created_at, from, until, ev.sig)?;
    (rebuilt.id == ev.id).then(|| format!("{created_at}.{from}.{until}.{}", hex::encode(ev.sig.serialize())))
}

/// The attestation in a link's `a=`, checked: rebuilt by `host_persona` over `host_runtime`, its
/// signature good, a player attestation, valid at `now`.
fn checked_attestation(a: &str, host_persona: &str, host_runtime: &[u8; 32], now: u64) -> Option<nostr::Event> {
    let mut parts = a.split('.');
    let created_at = parts.next()?.parse().ok()?;
    let from = parts.next()?.parse().ok()?;
    let until = parts.next()?.parse().ok()?;
    let sig = nostr::secp256k1::schnorr::Signature::from_slice(&hex::decode(parts.next()?).ok()?).ok()?;
    if parts.next().is_some() {
        return None;
    }
    let host = nostr::PublicKey::parse(host_persona).ok()?;
    let runtime = nostr::PublicKey::from_slice(host_runtime).ok()?;
    let ev = rebuilt_attestation(host, &runtime, created_at, from, until, sig)?;
    let attester = crate::runtime_identity::verify_player_attestation(&ev, &runtime, nostr::Timestamp::from(now)).ok()?;
    (attester == host).then_some(ev)
}

/// A fresh 16-byte bearer from the OS RNG. Panics only if the OS RNG is
/// unavailable, which is not a condition the game can meaningfully continue in.
pub fn mint_bearer() -> [u8; BEARER_LEN] {
    let mut b = [0u8; BEARER_LEN];
    getrandom::fill(&mut b).expect("OS RNG unavailable");
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Invite {
        Invite {
            host_persona: "npub1sg6plzptd64u62a878hep2kev88swjh3tw00gjsfl8f237lmu63q0uf63m"
                .to_string(),
            host_runtime: nostr::Keys::parse(&format!("{:064x}", 1)).unwrap().public_key().to_bytes(),
            relays: vec!["wss://nos.lol".to_string(), "wss://relay.damus.io".to_string()],
            bearer: [7u8; 16],
            expires_at: 2_000_000_000,
            world_name: "Ivy's Hollow & Co".to_string(),
            attestation: None,
        }
    }

    /// An invite whose host persona `host` attested its runtime key `runtime`.
    fn attested(host: &nostr::Keys, runtime: &nostr::Keys, now: u64) -> Invite {
        let att = pollster::block_on(crate::runtime_identity::mint_player_attestation(
            host,
            &runtime.public_key(),
            nostr::Timestamp::from(now),
            90,
        ))
        .unwrap();
        Invite {
            host_persona: nostr::ToBech32::to_bech32(&host.public_key()).unwrap(),
            host_runtime: runtime.public_key().to_bytes(),
            attestation: Some(att),
            expires_at: now + 3600,
            ..sample()
        }
    }

    /// 2026-12 security review: the link carries the host persona's attestation of its runtime
    /// key, and a link whose key is not the one the persona attested is refused, as is one whose
    /// attestation is broken. A link with none is called only for a runtime the book knows.
    #[test]
    fn an_invite_binds_its_runtime_key_to_the_host() {
        let now = nostr::Timestamp::now().as_secs();
        let (host, runtime) = (nostr::Keys::generate(), nostr::Keys::generate());
        let inv = attested(&host, &runtime, now);
        let link = inv.to_link();
        assert!(link.contains("&a="), "got {link}");
        let back = Invite::parse(&link, now).unwrap();
        assert_eq!(back, inv, "the attestation round-trips exactly");
        assert!(back.runtime_is_bound(&[]));

        // Someone else's key beside the host's npub, with the host's attestation.
        let mut swapped = inv.clone();
        swapped.host_runtime = nostr::Keys::generate().public_key().to_bytes();
        let swapped_link = link.replace(&hex::encode(inv.host_runtime), &hex::encode(swapped.host_runtime));
        // Fix round 2 (R1-L5): an `a=` that does not check counts as absent, and an unknown runtime key is
        // then not called.
        let unchecked = |link: &str, at: u64| {
            let inv = Invite::parse(link, at).expect("the link parses without its attestation");
            assert!(inv.attestation.is_none());
            assert!(!inv.runtime_is_bound(&[]), "an unknown runtime key is not called");
        };
        unchecked(&swapped_link, now);
        // The attacker's own attestation of their key, beside the host's npub.
        let other = attested(&nostr::Keys::generate(), &runtime, now);
        let other_a = other.to_link().split("&a=").nth(1).unwrap().to_string();
        let forged = format!("{}&a={other_a}", link.split("&a=").next().unwrap());
        unchecked(&forged, now);
        // An attestation that has run out (the link itself not yet expired).
        let later = now + 91 * 86_400;
        let long = Invite { expires_at: later + 3600, ..inv.clone() };
        unchecked(&long.to_link(), later);
        // One this build cannot read (another build's compact form): absent too.
        unchecked(&format!("{}&a=2.1.2.3.zz", link.split("&a=").next().unwrap()), now);

        // A link with no attestation (an older host): bound only by the book's runtime row.
        let bare = Invite { attestation: None, ..inv.clone() };
        let bare = Invite::parse(&bare.to_link(), now).unwrap();
        assert!(!bare.runtime_is_bound(&[]), "an unknown runtime key is not called");
        let row = |runtime_pubkey| crate::contacts::Contact {
            pubkey: host.public_key().to_bytes(),
            display_name: None,
            tier: crate::comms::Tier::Kith,
            scope: crate::contacts::Scope::Own,
            runtime_pubkey,
            added_via: crate::contacts::AddedVia::Import,
            added_at: 0,
            last_joined: None,
        };
        assert!(!bare.runtime_is_bound(&[row(None)]));
        assert!(!bare.runtime_is_bound(&[row(Some([9; 32]))]));
        assert!(bare.runtime_is_bound(&[row(Some(inv.host_runtime))]), "the runtime a verified call taught");
        // The final security review, L4: the refusal for such a link names the cure (the host updating); a
        // fresh link from the same older host would fail the same way.
        assert!(UNBOUND_INVITE.contains("older version") && UNBOUND_INVITE.contains("update"), "{UNBOUND_INVITE}");
    }

    #[test]
    fn round_trips_through_the_link() {
        let inv = sample();
        let link = inv.to_link();
        assert!(link.starts_with("axenstax://invite/2?"), "got {link}");
        let back = Invite::parse(&link, 1_000_000_000).unwrap();
        assert_eq!(back, inv);
    }

    #[test]
    fn world_name_is_percent_encoded_and_decoded() {
        let inv = sample();
        let link = inv.to_link();
        assert!(link.contains("w=Ivy%27s%20Hollow%20%26%20Co"), "got {link}");
        assert_eq!(
            Invite::parse(&link, 1_000_000_000).unwrap().world_name,
            "Ivy's Hollow & Co"
        );
    }

    #[test]
    fn rejects_a_foreign_scheme() {
        assert!(matches!(
            Invite::parse("https://example.com/?h=x", 0),
            Err(InviteError::BadScheme(_))
        ));
    }

    #[test]
    fn rejects_a_different_version() {
        let link = sample().to_link().replace("invite/2?", "invite/9?");
        assert!(matches!(Invite::parse(&link, 0), Err(InviteError::BadVersion(_))));
    }

    #[test]
    fn rejects_each_missing_field() {
        // Drop one required parameter at a time and assert the exact field name.
        for (param, field) in [("h=", "h"), ("k=", "k"), ("b=", "b"), ("x=", "x")] {
            let link = sample().to_link();
            let stripped: String = link
                .split('&')
                .filter(|seg| !seg.contains(param) || seg.starts_with("axenstax"))
                .collect::<Vec<_>>()
                .join("&");
            // The first segment carries the scheme; strip it there too when needed.
            let stripped = stripped
                .split('?')
                .map(|part| {
                    part.split('&')
                        .filter(|seg| !seg.starts_with(param))
                        .collect::<Vec<_>>()
                        .join("&")
                })
                .collect::<Vec<_>>()
                .join("?");
            assert_eq!(
                Invite::parse(&stripped, 1_000_000_000),
                Err(InviteError::MissingField(field)),
                "stripping {param} should name {field}: {stripped}"
            );
        }
    }

    #[test]
    fn rejects_an_expired_invite() {
        let inv = sample();
        assert_eq!(
            Invite::parse(&inv.to_link(), inv.expires_at + 1),
            Err(InviteError::Expired { expires_at: inv.expires_at, now: inv.expires_at + 1 })
        );
        // Exactly at the expiry second is still valid.
        assert!(Invite::parse(&inv.to_link(), inv.expires_at).is_ok());
    }

    #[test]
    fn rejects_a_relay_that_is_not_wss() {
        let link = sample().to_link().replace("wss%3A%2F%2Fnos.lol", "ws%3A%2F%2Fnos.lol");
        assert!(matches!(
            Invite::parse(&link, 1_000_000_000),
            Err(InviteError::RelayNotWss(_))
        ));
    }

    #[test]
    fn rejects_more_than_eight_relays() {
        let mut inv = sample();
        inv.relays = (0..9).map(|i| format!("wss://r{i}.example")).collect();
        assert_eq!(
            Invite::parse(&inv.to_link(), 1_000_000_000),
            Err(InviteError::TooManyRelays(9))
        );
    }

    #[test]
    fn rejects_a_malformed_runtime_key() {
        let link = sample().to_link().replace(&hex::encode(sample().host_runtime), "notlongenough");
        assert_eq!(Invite::parse(&link, 1_000_000_000), Err(InviteError::BadField("k")));
    }

    #[test]
    fn handover_invite_rejects_duplicate_security_scalars_and_invalid_context() {
        let sample = sample();
        for (key, value) in [("h", sample.host_persona.clone()), ("k", hex::encode(sample.host_runtime)), ("b", hex::encode(sample.bearer)), ("x", sample.expires_at.to_string())] {
            assert_eq!(Invite::parse(&format!("{}&{key}={value}", sample.to_link()), 100), Err(InviteError::BadField(key)));
        }
        let mut bad = sample.clone();
        bad.host_persona = "npub1malformed".into();
        assert_eq!(Invite::parse(&bad.to_link(), 100), Err(InviteError::BadField("root context")));
        let mut bad = sample;
        bad.relays.clear();
        assert_eq!(Invite::parse(&bad.to_link(), 100), Err(InviteError::BadField("root context")));
    }

    #[test]
    fn mint_bearer_is_not_all_zeroes_and_differs_between_calls() {
        let a = mint_bearer();
        let b = mint_bearer();
        assert_ne!(a, [0u8; BEARER_LEN], "a zero bearer would admit by accident");
        assert_ne!(a, b, "each invite gets a fresh bearer");
    }
}
