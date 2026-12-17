//! Canonical invite capability context. Cosmetic names never enter its digest.
use super::{Error, Hash, Result, codec::frame};
use nostr::{FromBech32, PublicKey, ToBech32, Url};

pub const CONTEXT_LIMIT: usize = 18 * 1024;
const ROOT_DOMAIN: &str = "AxeNStax/handover/root-context/v1";

/// Validated public root binding; bearer is passed separately to key derivation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootContext {
    runtime: Hash,
    persona: Hash,
    expiry: u64,
    relays: Vec<String>,
    digest: Hash,
}
impl RootContext {
    pub fn new(
        runtime: Hash,
        persona_npub: &str,
        expiry: u64,
        relays: &[String],
        now: u64,
    ) -> Result<Self> {
        PublicKey::from_slice(&runtime)
            .and_then(|key| {
                key.xonly()?;
                Ok(key)
            })
            .map_err(|_| Error::Invalid("runtime curve point"))?;
        let persona = canonical_npub(persona_npub)?;
        if expiry < now {
            return Err(Error::Invalid("expired invite"));
        }
        if relays.is_empty() || relays.len() > 8 {
            return Err(Error::Limit("relay count"));
        }
        let mut total = 0usize;
        for relay in relays {
            validate_relay(relay)?;
            total = total
                .checked_add(relay.len())
                .ok_or(Error::Limit("relay bytes"))?;
            if total > 16_384 {
                return Err(Error::Limit("relay bytes"));
            }
        }
        let mut relays = relays.to_vec();
        relays.sort();
        relays.dedup();
        let mut out = Vec::new();
        frame(&mut out, ROOT_DOMAIN.as_bytes());
        out.extend_from_slice(&2u32.to_be_bytes());
        out.extend_from_slice(&runtime);
        out.extend_from_slice(&persona);
        out.extend_from_slice(&expiry.to_be_bytes());
        out.extend_from_slice(&(relays.len() as u32).to_be_bytes());
        for relay in &relays {
            frame(&mut out, relay.as_bytes());
        }
        if out.len() > CONTEXT_LIMIT {
            return Err(Error::Limit("root context"));
        }
        Ok(Self {
            runtime,
            persona,
            expiry,
            relays,
            digest: super::hash(&out),
        })
    }
    pub fn runtime(&self) -> Hash {
        self.runtime
    }
    pub fn persona(&self) -> Hash {
        self.persona
    }
    pub fn expiry(&self) -> u64 {
        self.expiry
    }
    pub fn relays(&self) -> &[String] {
        &self.relays
    }
    pub fn digest(&self) -> Hash {
        self.digest
    }
}

pub fn canonical_npub(value: &str) -> Result<Hash> {
    let key = PublicKey::from_bech32(value).map_err(|_| Error::Invalid("npub"))?;
    if key.to_bech32().map_err(|_| Error::Invalid("npub"))? != value {
        return Err(Error::Invalid("noncanonical npub"));
    }
    PublicKey::from_slice(&key.to_bytes())
        .and_then(|key| {
            key.xonly()?;
            Ok(key)
        })
        .map_err(|_| Error::Invalid("persona curve point"))?;
    Ok(key.to_bytes())
}

/// The relay rule every stored operation applies. Production builds accept
/// only the strict `wss://` rule (`validate_relay_strict`); a test build
/// additionally accepts the in-process loopback relay fixture,
/// `ws://127.0.0.1:<port>`, and nothing else.
pub fn validate_relay(value: &str) -> Result<()> {
    #[cfg(test)]
    if test_loopback(value) {
        return Ok(());
    }
    validate_relay_strict(value)
}

#[cfg(test)]
fn test_loopback(value: &str) -> bool {
    Url::parse(value).is_ok_and(|u| {
        u.scheme() == "ws"
            && u.host_str() == Some("127.0.0.1")
            && u.port().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
            && value.starts_with("ws://127.0.0.1:")
            && value.trim() == value
    })
}

/// The production relay rule, compiled into every build: `wss://` with a
/// host, no credentials, no fragment, no surrounding whitespace, unrewritten.
pub fn validate_relay_strict(value: &str) -> Result<()> {
    if value.is_empty() || value.len() > 2048 {
        return Err(Error::Limit("relay URL"));
    }
    let url = Url::parse(value).map_err(|_| Error::Invalid("relay URL"))?;
    if url.scheme() != "wss"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || value.trim() != value
        || !value.starts_with("wss://")
    {
        return Err(Error::Invalid("relay URL"));
    }
    Ok(())
}

/// The 2026-12 security review: a relay the recipient's handover lookups never contact, because the host
/// names the relays: a loopback, private (RFC 1918, unique-local, shared 100.64/10), link-local,
/// unspecified, broadcast or multicast address, or a `localhost`, `.local`, `.lan`, `.internal` or
/// `.home.arpa` name. An unparsable URL counts too. A name that resolves to such an address is not caught
/// here. A test build exempts the in-process loopback relay fixture.
pub fn private_relay_host(value: &str) -> bool {
    #[cfg(test)]
    if test_loopback(value) {
        return false;
    }
    let Some(host) = Url::parse(value).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase)) else { return true };
    if let Some(v6) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        let Ok(ip) = v6.parse::<std::net::Ipv6Addr>() else { return true };
        let first = ip.segments()[0];
        return ip.is_loopback()
            || ip.is_unspecified()
            || ip.is_multicast()
            || first & 0xfe00 == 0xfc00
            || first & 0xffc0 == 0xfe80
            || ip.to_ipv4_mapped().is_some_and(private_v4);
    }
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        return private_v4(ip);
    }
    let name = host.trim_end_matches('.');
    name == "localhost" || [".localhost", ".local", ".lan", ".internal", ".home.arpa"].iter().any(|s| name.ends_with(s))
}

/// Whether every relay in `relays` is one [`private_relay_host`] refuses: a handover or continuation over
/// them can never be checked by a recipient, so it is refused before it starts, and a waiting import over
/// them says so rather than retrying.
pub fn only_private_relays(relays: &[String]) -> bool {
    relays.iter().all(|r| private_relay_host(r))
}

/// What [`crate::handover::live::continuation::lookup`] fails with when every relay is private.
pub const PRIVATE_RELAYS_ERROR: crate::handover::Error = crate::handover::Error::Invalid("every relay is on a private network");

fn private_v4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0
        || (a == 100 && b & 0xc0 == 64)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// P1: the loopback allowance is test-only. The production validator
    /// still refuses plaintext and non-loopback `ws://` (and the loopback
    /// fixture URL itself); the test wrapper admits only the fixture shape.
    #[test]
    fn handover_production_relay_validator_refuses_plaintext_and_loopback() {
        for url in ["ws://127.0.0.1:4000", "ws://relay.example", "ws://localhost:4000", "http://relay.example"] {
            assert!(validate_relay_strict(url).is_err(), "production accepted {url}");
        }
        assert!(validate_relay_strict("wss://relay.example").is_ok());
        assert!(validate_relay("ws://127.0.0.1:4000").is_ok(), "the test fixture shape");
        for url in ["ws://relay.example", "ws://localhost:4000", "ws://127.0.0.1", "ws://user@127.0.0.1:4000", "ws://10.0.0.1:4000"] {
            assert!(validate_relay(url).is_err(), "the test wrapper accepted {url}");
        }
    }
    /// The 2026-12 security review: the recipient's lookups never contact a host on its own network.
    #[test]
    fn handover_recipient_lookups_refuse_private_relay_hosts() {
        for url in [
            "wss://127.0.0.1:9000/",
            "wss://127.1/",
            "wss://10.0.0.1/",
            "wss://172.16.4.2/",
            "wss://192.168.1.1:8443/",
            "wss://169.254.1.1/",
            "wss://100.64.0.1/",
            "wss://0.0.0.0/",
            "wss://255.255.255.255/",
            "wss://[::1]/",
            "wss://[fe80::1]/",
            "wss://[fd00::1]/",
            "wss://[::ffff:192.168.1.1]/",
            "wss://localhost/",
            "wss://LocalHost./",
            "wss://router.local/",
            "wss://box.lan/",
            "wss://relay.home.arpa/",
            "not a url",
        ] {
            assert!(private_relay_host(url), "a private relay host passed: {url}");
        }
        for url in ["wss://relay.example", "wss://relay.example:8443/x", "wss://8.8.8.8/", "wss://[2001:db8::1]/", "wss://local.example/"] {
            assert!(!private_relay_host(url), "a public relay host was refused: {url}");
        }
        assert!(!private_relay_host("ws://127.0.0.1:4000"), "the test fixture shape");
    }
    #[test]
    fn handover_context_order_is_canonical_but_path_is_not_rewritten() {
        let k = nostr::Keys::generate();
        let npub = k.public_key().to_bech32().unwrap();
        let rs = vec![
            "wss://relay.example/b".into(),
            "wss://relay.example/a".into(),
        ];
        let a = RootContext::new(k.public_key().to_bytes(), &npub, 900, &rs, 100).unwrap();
        let mut reversed = rs.clone();
        reversed.reverse();
        reversed.push(rs[0].clone());
        assert_eq!(
            a,
            RootContext::new(k.public_key().to_bytes(), &npub, 900, &reversed, 100).unwrap()
        );
        let b = RootContext::new(
            k.public_key().to_bytes(),
            &npub,
            900,
            &["wss://relay.example/a/".into()],
            100,
        )
        .unwrap();
        assert_ne!(a.digest(), b.digest());
        assert!(
            RootContext::new(
                k.public_key().to_bytes(),
                &npub,
                900,
                &vec![rs[0].clone(); 9],
                100
            )
            .is_err()
        );
    }
    #[test]
    fn handover_context_rejects_identity_and_url_substitution() {
        let k = nostr::Keys::generate();
        let npub = k.public_key().to_bech32().unwrap();
        for bad in [
            "https://relay.example",
            "wss://a@relay.example",
            "wss://relay.example/#x",
            " wss://relay.example",
        ] {
            assert!(validate_relay(bad).is_err());
        }
        assert!(canonical_npub(&k.public_key().to_hex()).is_err());
        assert!(
            RootContext::new([255; 32], &npub, 900, &["wss://relay.example".into()], 100).is_err()
        );
        assert!(
            RootContext::new(
                k.public_key().to_bytes(),
                &npub,
                99,
                &["wss://relay.example".into()],
                100
            )
            .is_err()
        );
    }
}
