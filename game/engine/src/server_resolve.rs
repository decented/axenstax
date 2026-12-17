//! npub→address resolution: the relay defaults and the resolved-server types
//! (Spec A task 4).
//!
//! The selection itself lives in [`crate::server_resolve_native`], which checks
//! every relay record's signature before it takes an endpoint from it (2026-12
//! security review). It used to live here as a signature-blind core shared with
//! the web build; the web build joins no server, and a relay could pick the
//! address a player's signed join went to through it, so it is gone.

/// Default public relays — the shipped "Your relays" list
/// (`GraphicsSettings.online_relays`) that the native app uses for sign-in,
/// online-play setup (rendezvous), Server Card discovery, Signet contacts
/// pairing and the release feed, plus the operator's default pairing relay.
/// Third-party relays only: AxeNStax operates no relay that is a default
/// anywhere (CLAUDE.md red line 2). `relay.trotters.cc` is ours; a player may
/// add it, but it is never shipped as a default.
pub const PUBLIC_DEFAULT_RELAYS: [&str; 3] = [
    "wss://relay.damus.io",
    "wss://nos.lol",
    "wss://relay.primal.net",
];

/// Every Server Card / discovery default, as owned strings.
pub fn public_default_relays() -> Vec<String> {
    PUBLIC_DEFAULT_RELAYS.iter().map(|s| s.to_string()).collect()
}

/// The resolved live server, ready to dial (native only: the web build joins no server).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct ResolvedServer {
    /// Dialable endpoints, in preference order.
    pub endpoints: Vec<String>,
    pub name: String,
    pub about: String,
    pub region: String,
    pub players_cur: u16,
    pub players_max: u16,
    pub protocol: u32,
    pub privacy: String,
    /// The operator npub this resolved to (carried through for the join pin).
    pub operator_npub: String,
}

/// Why a relay's records resolved no server.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolveError {
    /// No card signed by the attested runtime key and naming the operator.
    NoCard,
    /// The signed card carries no dialable endpoint.
    NoEndpoint,
}
