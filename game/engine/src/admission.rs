// The seam's only consumer today is the native `ws_transport` accept loop, so
// its items are dead on the wasm build — each carries a target-scoped
// `cfg_attr(wasm32, allow(dead_code))` (future policies + the Operator Console
// in Spec B consume them too).
//! Admission control seam (Spec A §6).
//!
//! Today the only policy is a hard player cap. The seam exists so future
//! policies — Queue, OneInOneOut, BitcoinGated (pay-to-enter, on the
//! non-custodial settlement canon ADR-004 / Spec 6 §1.5) — drop in *here*
//! instead of editing the accept path. Pure + unit-tested; the caller (the
//! server accept loop) supplies the live counts.

/// How the server decides whether to admit a new connection at capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native-only consumer (ws_transport)
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native-only consumer (ws_transport)
pub enum AdmissionPolicy {
    /// Reject once the cap is reached — today's behaviour.
    #[default]
    HardCap,
    // Future variants (Spec A §6): Queue, OneInOneOut, BitcoinGated. Each will
    // take more context (a queue position, a payment proof) — which is exactly
    // why admission is a seam and not an inline `if`.
}

/// The decision for one prospective join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// Let the connection through.
    Admit,
    /// Refuse it, with a human-readable reason (surfaced to the client where the
    /// transport allows).
    Reject(String),
}

/// Decide whether to admit a connection. `current` = remote players already
/// connected; `max` = the configured cap.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))] // native-only consumer (ws_transport)
pub fn decide(policy: AdmissionPolicy, current: usize, max: usize) -> Admission {
    match policy {
        AdmissionPolicy::HardCap => {
            if current >= max {
                Admission::Reject("Server full".to_string())
            } else {
                Admission::Admit
            }
        }
    }
}

/// Hand a reserved seat back to the shared remote-player counter. Saturating:
/// a double release (or one for a seat that was never reserved, e.g. an
/// in-process test transport) can never wrap the counter to "permanently full"
/// (engine audit 2026-06-04, D).
#[cfg(not(target_arch = "wasm32"))]
pub fn release_seat(current: &std::sync::atomic::AtomicUsize) {
    use std::sync::atomic::Ordering;
    // `fetch_update` is deprecated (renamed `try_update`) from Rust 1.99, but
    // `try_update` is not available on older stable toolchains still in use.
    #[allow(deprecated)]
    let _ = current.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
}

/// 2026-12 security review (A3): connections that have not finished their join are counted in their own
/// pool, not against the player seats, so a few idle sockets can no longer keep a server full. The pool has a
/// total cap and a cap per source address (an IPv6 address counts by its /64, and its /56 and /48 have wider
/// caps), so one source cannot fill it.
/// A connection takes a [`PreAuthTicket`] at accept and gives it back when its join completes or the
/// connection goes, whichever is first.
#[cfg(not(target_arch = "wasm32"))]
pub mod pre_auth {
    use std::collections::HashMap;
    use std::net::IpAddr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    /// At most this many connections may be waiting to finish their join at once. It is larger than any
    /// usual seat count: an honest join waits here for at most the join challenge's minute (the player's
    /// signer approving on their phone).
    pub const PRE_AUTH_POOL: usize = 32;

    /// At most this many of them from one source address (a household behind one router joining together
    /// fits).
    pub const PRE_AUTH_PER_SOURCE: usize = 4;

    /// The wider IPv6 networks a /64 belongs to, and how many times [`PRE_AUTH_PER_SOURCE`] each may hold
    /// (the 2026-12 security review, R1-M2): one subscriber's allocation (often a /56, sometimes a /48) holds
    /// many /64s, so without these one home connection could hold the whole pool. A /48 holds at most half
    /// of [`PRE_AUTH_POOL`].
    const IPV6_WIDER: [(u8, usize); 2] = [(56, 2), (48, 4)];

    /// The address a pending connection is counted against: an IPv4 address (an IPv4-mapped IPv6 address
    /// counts as its IPv4 address), or the /64 network of an IPv6 address.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Source(IpAddr);

    impl Source {
        pub fn of(ip: IpAddr) -> Source {
            match ip {
                IpAddr::V4(v4) => Source(IpAddr::V4(v4)),
                IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                    Some(v4) => Source(IpAddr::V4(v4)),
                    None => Source(IpAddr::V6(prefix(v6, 64))),
                },
            }
        }

        /// Every count this source is held to, with its cap: itself, and for IPv6 its /56 and /48.
        fn counts(self, per_source: usize) -> Vec<(Key, usize)> {
            let mut out = vec![(Key(self.0, 0), per_source)];
            if let IpAddr::V6(v6) = self.0 {
                for (bits, times) in IPV6_WIDER {
                    out.push((Key(IpAddr::V6(prefix(v6, bits)), bits), per_source.saturating_mul(times)));
                }
            }
            out
        }
    }

    /// The first `bits` bits of `v6` (a multiple of 8), the rest zero.
    fn prefix(v6: std::net::Ipv6Addr, bits: u8) -> std::net::Ipv6Addr {
        let mut octets = v6.octets();
        octets[usize::from(bits / 8)..].fill(0);
        std::net::Ipv6Addr::from(octets)
    }

    /// One count in the pool: a source (prefix 0) or a wider IPv6 network and its prefix length.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    struct Key(IpAddr, u8);

    /// Whether a connection from `ip` is the reverse proxy in front of this server, whose
    /// `X-Forwarded-For` is believed: a loopback peer only. The dedicated server's image runs its TLS front
    /// (Caddy) in the same container and proxies `/ws` to `127.0.0.1`, and Caddy writes the header itself
    /// from the address it saw. Any other peer, a LAN or container-network address included, is counted
    /// by its own address and its header is ignored, so it can neither dodge the per-source cap nor pose
    /// as other clients (the 2026-12 security review, R1-M2).
    pub fn is_proxy_peer(ip: IpAddr) -> bool {
        match ip {
            IpAddr::V4(v4) => v4.is_loopback(),
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(v6.is_loopback(), |v4| v4.is_loopback()),
        }
    }

    /// The client address a proxy appended to `X-Forwarded-For`: its last entry.
    pub fn forwarded_client(header: &str) -> Option<IpAddr> {
        let last = header.rsplit(',').next()?.trim();
        last.parse::<IpAddr>()
            .ok()
            .or_else(|| last.parse::<std::net::SocketAddr>().ok().map(|a| a.ip()))
    }

    #[derive(Default)]
    struct State {
        total: usize,
        by_key: HashMap<Key, usize>,
    }

    impl State {
        /// Count one more from `source`, if neither it nor a wider network it is in is at its cap.
        fn take(&mut self, source: Source, per_source: usize) -> bool {
            let counts = source.counts(per_source);
            if counts.iter().any(|(key, cap)| self.by_key.get(key).copied().unwrap_or(0) >= *cap) {
                return false;
            }
            for (key, _) in counts {
                *self.by_key.entry(key).or_insert(0) += 1;
            }
            true
        }

        fn give(&mut self, source: Source) {
            for (key, _) in source.counts(0) {
                if let Some(n) = self.by_key.get_mut(&key) {
                    *n = n.saturating_sub(1);
                    if *n == 0 {
                        self.by_key.remove(&key);
                    }
                }
            }
        }
    }

    /// The pool of pending connections one accept loop shares.
    pub struct PreAuthPool {
        state: Mutex<State>,
        total_cap: usize,
        per_source_cap: usize,
    }

    /// Why a pending connection was refused.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Refusal {
        /// Too many connections are waiting to join.
        PoolFull,
        /// Too many of them are from this address.
        SourceFull,
    }

    impl Refusal {
        /// What the player is told (the final security review, L11): one line, at most a WebSocket close
        /// frame's 123 bytes.
        pub fn words(self) -> &'static str {
            match self {
                Refusal::PoolFull => "Too many players are joining this server at once. Try again in a minute.",
                Refusal::SourceFull => "Too many players are joining from your network at once. Try again in a minute.",
            }
        }
    }

    impl std::fmt::Display for Refusal {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Refusal::PoolFull => f.write_str("too many joins are waiting"),
                Refusal::SourceFull => f.write_str("too many joins are waiting from one address"),
            }
        }
    }

    impl PreAuthPool {
        pub fn new() -> Arc<PreAuthPool> {
            PreAuthPool::with_caps(PRE_AUTH_POOL, PRE_AUTH_PER_SOURCE)
        }

        pub fn with_caps(total_cap: usize, per_source_cap: usize) -> Arc<PreAuthPool> {
            Arc::new(PreAuthPool { state: Mutex::new(State::default()), total_cap, per_source_cap })
        }

        fn lock(&self) -> std::sync::MutexGuard<'_, State> {
            self.state.lock().unwrap_or_else(|e| e.into_inner())
        }

        /// How many connections are waiting to finish their join.
        pub fn pending(&self) -> usize {
            self.lock().total
        }

        /// Take a place in the pool for a connection from `ip`. A connection from a reverse proxy
        /// ([`is_proxy_peer`]) counts only against the total until [`PreAuthTicket::rekey`] names the client
        /// the proxy forwarded: every client behind it shares its address.
        pub fn admit(self: &Arc<Self>, ip: IpAddr) -> Result<PreAuthTicket, Refusal> {
            let mut state = self.lock();
            if state.total >= self.total_cap {
                return Err(Refusal::PoolFull);
            }
            let source = if is_proxy_peer(ip) { None } else { Some(Source::of(ip)) };
            if let Some(source) = source
                && !state.take(source, self.per_source_cap)
            {
                return Err(Refusal::SourceFull);
            }
            state.total += 1;
            drop(state);
            Ok(PreAuthTicket { pool: self.clone(), live: AtomicBool::new(true), source: Mutex::new(source) })
        }
    }

    /// One pending connection's place in its [`PreAuthPool`]: given back by [`PreAuthTicket::end`] (the
    /// join completed) or when dropped (the connection went).
    pub struct PreAuthTicket {
        pool: Arc<PreAuthPool>,
        live: AtomicBool,
        source: Mutex<Option<Source>>,
    }

    impl PreAuthTicket {
        /// Count the connection against `ip` instead (the client address a proxy forwarded). `false`, with
        /// the ticket unchanged, when that address already has its share waiting.
        pub fn rekey(&self, ip: IpAddr) -> bool {
            let to = Source::of(ip);
            let mut mine = self.source.lock().unwrap_or_else(|e| e.into_inner());
            if !self.live.load(Ordering::Acquire) || *mine == Some(to) {
                return true;
            }
            let mut state = self.pool.lock();
            if !state.take(to, self.pool.per_source_cap) {
                return false;
            }
            if let Some(from) = mine.replace(to) {
                state.give(from);
            }
            true
        }

        /// The join completed (or the connection is gone): give the place back. Once only.
        pub fn end(&self) {
            let mine = self.source.lock().unwrap_or_else(|e| e.into_inner());
            if !self.live.swap(false, Ordering::AcqRel) {
                return;
            }
            let mut state = self.pool.lock();
            if let Some(source) = *mine {
                state.give(source);
            }
            state.total = state.total.saturating_sub(1);
        }
    }

    impl Drop for PreAuthTicket {
        fn drop(&mut self) {
            self.end();
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn ip(s: &str) -> IpAddr {
            s.parse().unwrap()
        }

        #[test]
        fn the_pool_caps_its_total_and_each_source() {
            let pool = PreAuthPool::with_caps(3, 2);
            let a1 = pool.admit(ip("203.0.113.1")).unwrap();
            let _a2 = pool.admit(ip("203.0.113.1")).unwrap();
            assert_eq!(pool.admit(ip("203.0.113.1")).err(), Some(Refusal::SourceFull));
            let _b = pool.admit(ip("203.0.113.2")).unwrap();
            assert_eq!(pool.admit(ip("203.0.113.3")).err(), Some(Refusal::PoolFull));
            a1.end();
            a1.end();
            assert_eq!(pool.pending(), 2, "ending twice gives one place back");
            drop(a1);
            assert_eq!(pool.pending(), 2, "and dropping it after gives nothing more");
            let _a3 = pool.admit(ip("203.0.113.1")).unwrap();
            assert_eq!(pool.pending(), 3);
        }

        #[test]
        fn a_lan_peer_is_held_to_its_own_share() {
            // R1-M2: a private address is not a proxy, so it cannot fill the pool by itself.
            let pool = PreAuthPool::with_caps(32, 4);
            let held: Vec<_> = (0..4).map(|_| pool.admit(ip("192.168.1.50")).unwrap()).collect();
            assert_eq!(pool.admit(ip("192.168.1.50")).err(), Some(Refusal::SourceFull));
            assert_eq!(held.len(), 4);
        }

        #[test]
        fn an_ipv6_source_counts_by_its_64() {
            let pool = PreAuthPool::with_caps(10, 1);
            let _a = pool.admit(ip("2001:db8:1:2::1")).unwrap();
            assert_eq!(pool.admit(ip("2001:db8:1:2:ffff::9")).err(), Some(Refusal::SourceFull));
            assert!(pool.admit(ip("2001:db8:1:3::1")).is_ok());
        }

        #[test]
        fn a_ticket_moves_to_the_forwarded_address_only_when_it_has_room() {
            let pool = PreAuthPool::with_caps(10, 1);
            let proxied = pool.admit(ip("127.0.0.1")).unwrap();
            // The proxy's own address is not capped: every client behind it shares it.
            let other = pool.admit(ip("127.0.0.1")).unwrap();
            assert!(proxied.rekey(ip("198.51.100.7")));
            assert!(!other.rekey(ip("198.51.100.7")), "that client already has its share waiting");
            drop(proxied);
            assert!(other.rekey(ip("198.51.100.7")));
            drop(other);
            assert_eq!(pool.pending(), 0);
        }

        #[test]
        fn wider_ipv6_networks_are_capped_too() {
            // R1-M2: one /56 (a home allocation) holds 256 /64s; it may hold twice one source's share,
            // and a /48 four times, so one subscriber cannot fill the pool.
            let pool = PreAuthPool::with_caps(32, 4);
            let mut held = Vec::new();
            // Two /56s (the third /64 segment's top byte), two /64s in each, four addresses in each /64.
            for sub in 0..2u16 {
                for net in 0..2u16 {
                    for host in 0..4u16 {
                        held.push(pool.admit(ip(&format!("2001:db8:1:{:x}::{:x}", (sub << 8) | net, host + 1))).unwrap());
                    }
                }
                let third = format!("2001:db8:1:{:x}::1", (sub << 8) | 0xff);
                assert_eq!(pool.admit(ip(&third)).err(), Some(Refusal::SourceFull), "the /56 is full");
            }
            assert_eq!(held.len(), 32 / 2);
            assert_eq!(pool.admit(ip("2001:db8:1:ff00::1")).err(), Some(Refusal::SourceFull), "the /48 is full");
            assert!(pool.admit(ip("2001:db8:2::1")).is_ok(), "another /48 still gets in");
            held.clear();
            assert_eq!(pool.pending(), 0, "every count is given back");
            assert!(pool.admit(ip("2001:db8:1:ff::1")).is_ok());
        }

        #[test]
        fn only_a_loopback_peer_is_a_proxy_and_its_last_forwarded_entry_is_the_client() {
            assert!(is_proxy_peer(ip("127.0.0.1")));
            assert!(is_proxy_peer(ip("::1")));
            assert!(is_proxy_peer(ip("::ffff:127.0.0.1")));
            // R1-M2: a LAN or container-network peer is counted by its own address, its header ignored.
            assert!(!is_proxy_peer(ip("172.18.0.2")));
            assert!(!is_proxy_peer(ip("192.168.1.20")));
            assert!(!is_proxy_peer(ip("10.0.2.100")));
            assert!(!is_proxy_peer(ip("fd00::2")));
            assert!(!is_proxy_peer(ip("203.0.113.1")));
            assert!(!is_proxy_peer(ip("2001:db8::1")));
            assert_eq!(forwarded_client("10.0.0.1, 198.51.100.7"), Some(ip("198.51.100.7")));
            assert_eq!(forwarded_client("2001:db8::5"), Some(ip("2001:db8::5")));
            assert_eq!(forwarded_client("not an address"), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_seat_never_underflows() {
        let c = std::sync::atomic::AtomicUsize::new(1);
        release_seat(&c);
        release_seat(&c);
        assert_eq!(c.load(std::sync::atomic::Ordering::Relaxed), 0);
    }

    #[test]
    fn hardcap_admits_below_cap() {
        assert_eq!(decide(AdmissionPolicy::HardCap, 0, 8), Admission::Admit);
        assert_eq!(decide(AdmissionPolicy::HardCap, 7, 8), Admission::Admit);
    }

    #[test]
    fn hardcap_rejects_at_and_over_cap() {
        assert_eq!(
            decide(AdmissionPolicy::HardCap, 8, 8),
            Admission::Reject("Server full".into())
        );
        assert_eq!(
            decide(AdmissionPolicy::HardCap, 9, 8),
            Admission::Reject("Server full".into())
        );
    }

    #[test]
    fn hardcap_zero_cap_rejects_everyone() {
        assert_eq!(
            decide(AdmissionPolicy::HardCap, 0, 0),
            Admission::Reject("Server full".into())
        );
    }

    #[test]
    fn default_policy_is_hardcap() {
        assert_eq!(AdmissionPolicy::default(), AdmissionPolicy::HardCap);
    }
}
