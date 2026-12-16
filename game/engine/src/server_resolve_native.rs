#![cfg(not(target_arch = "wasm32"))]
//! Native npub→address resolution: fetch the operator's attestation + the
//! delegate's card from relays and feed the cross-platform selection core
//! ([`crate::server_resolve`]).
//!
//! **Owner boundary:** the websocket round-trips ([`query_events`],
//! [`resolve_by_npub`]) need a live relay and are verified by the owner. The
//! pure pieces are tested elsewhere — the REQ builder in
//! [`crate::server_identity::admin_relay`] and the selection logic in
//! [`crate::server_resolve`]. Per design §4, the connect-time join proof is the
//! trust anchor; this resolver only *finds an address to dial*.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

use crate::server_identity::admin_relay::{parse_relay_frame, query_req, RelayFrame};
use crate::server_identity::attestation::ATTESTATION_KIND;
use crate::server_identity::server_card::CARD_KIND;
use crate::server_resolve::{
    delegate_runtime_hex, parse_raw_events, resolve_from_raw, RawEvent, ResolvedServer,
};

/// The default relay set (operator-overridable via `--card-relays`).
#[allow(dead_code)] // the discovery relay default; relay_defaults_lint pins it, no runtime caller yet (Spec A task 7)
pub fn default_relays() -> Vec<String> {
    crate::server_resolve::public_default_relays()
}

/// How long one relay has to open its socket (TLS and WebSocket handshake
/// included) and take the query. A relay that accepts TCP and never finishes
/// the handshake must not hold the join (the 2026-12 security review).
const CONNECT_CAP: Duration = Duration::from_secs(3);
/// How long one query waits for its answer, to EOSE.
const QUERY_CAP: Duration = Duration::from_secs(5);
/// The whole resolve, every relay and both lookups. The join waits on it, so
/// this is the longest a join by npub can take to find its server.
pub const RESOLVE_CAP: Duration = Duration::from_secs(10);
/// The most events kept from one query: an operator has a handful of
/// attestations and a runtime key one card.
const MAX_EVENTS: usize = 32;
/// The largest frame read from a relay. A card or attestation is about 1 KiB.
const MAX_FRAME: usize = 64 * 1024;

/// OWNER BOUNDARY (live relay). Open a one-shot subscription for stored events of
/// `kinds` authored by `author_hex`, collecting each event's JSON until EOSE,
/// [`QUERY_CAP`] or [`MAX_EVENTS`]. The connect and the send share
/// [`CONNECT_CAP`]. Returns whatever arrived (empty on connect failure).
pub async fn query_events(relay_url: &str, kinds: &[u16], author_hex: &str) -> Vec<String> {
    use tokio::time::{Instant, timeout_at};
    let mut out: Vec<String> = Vec::new();
    let opened = Instant::now() + CONNECT_CAP;
    let config = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME));
    let Ok(Ok((ws, _))) =
        timeout_at(opened, tokio_tungstenite::connect_async_with_config(relay_url, Some(config), false)).await
    else {
        return out;
    };
    let (mut sink, mut stream) = ws.split();
    let req = query_req("axe-resolve", kinds, author_hex);
    if !matches!(timeout_at(opened, sink.send(Message::Text(req.into()))).await, Ok(Ok(()))) {
        return out;
    }
    let _ = tokio::time::timeout(QUERY_CAP, async {
        while out.len() < MAX_EVENTS {
            let Some(Ok(Message::Text(t))) = stream.next().await else { break };
            match parse_relay_frame(&t) {
                RelayFrame::Event { event_json, .. } => out.push(event_json),
                RelayFrame::Eose(_) => break,
                _ => {}
            }
        }
    })
    .await;
    out
}

/// OWNER BOUNDARY (live relay). Resolve an operator npub to a live server by
/// querying `relays` in order: fetch the attestation, follow it to the delegate
/// runtime key, fetch the card, and select via the cross-platform core. The
/// join proof on connect is the real trust check (design §4).
///
/// The whole resolve is bounded by [`RESOLVE_CAP`]: the join waits on it.
pub async fn resolve_by_npub(
    operator_npub: &str,
    relays: &[String],
) -> Result<ResolvedServer, String> {
    tokio::time::timeout(RESOLVE_CAP, resolve_by_npub_inner(operator_npub, relays))
        .await
        .map_err(|_| format!("could not resolve {operator_npub}: the relays took too long"))?
}

async fn resolve_by_npub_inner(
    operator_npub: &str,
    relays: &[String],
) -> Result<ResolvedServer, String> {
    let op_hex = nostr::PublicKey::parse(operator_npub)
        .map_err(|e| format!("bad operator npub: {e}"))?
        .to_hex();
    for relay in relays {
        let atts: Vec<RawEvent> =
            parse_raw_events(&query_events(relay, &[ATTESTATION_KIND], &op_hex).await);
        let Some(runtime_hex) = delegate_runtime_hex(&atts, ATTESTATION_KIND, &op_hex) else {
            continue; // no anchor on this relay — try the next
        };
        let cards: Vec<RawEvent> =
            parse_raw_events(&query_events(relay, &[CARD_KIND], &runtime_hex).await);
        if let Ok(resolved) =
            resolve_from_raw(&op_hex, operator_npub, ATTESTATION_KIND, CARD_KIND, &atts, &cards)
        {
            return Ok(resolved);
        }
    }
    Err(format!(
        "could not resolve {operator_npub} on any relay"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_discovery_relays_are_public_only() {
        let d = default_relays();
        assert!(!d.is_empty());
        assert!(d.iter().all(|r| !r.contains("trotters")), "red line 2: no AxeNStax relay in discovery defaults");
    }

    /// A first relay that accepts TCP and never finishes the handshake does
    /// not hold the resolve: the second relay's records are found in bound
    /// (the 2026-12 security review).
    #[test]
    fn a_stalled_first_relay_does_not_hold_the_resolve() {
        use crate::test_relays::{MockRelay, eose_frame};
        use nostr::{EventBuilder, JsonUtil, Keys, Kind, Tag, Timestamp};
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let (op, runtime) = (Keys::generate(), Keys::generate());
        let now = Timestamp::now().as_secs();
        let att = rt
            .block_on(crate::server_identity::attestation::mint_attestation(
                &op,
                &runtime.public_key(),
                Timestamp::from(now - 60),
                Timestamp::from(now + 86_400),
                &[CARD_KIND],
                "S",
                None,
            ))
            .unwrap();
        let card = EventBuilder::new(Kind::Custom(CARD_KIND), "")
            .tags([
                Tag::parse(["d", "server"]).unwrap(),
                Tag::parse(["op", &op.public_key().to_hex()]).unwrap(),
                Tag::parse(["endpoint", "ws://198.51.100.7:6767"]).unwrap(),
                Tag::parse(["name", "Test"]).unwrap(),
            ])
            .sign_with_keys(&runtime)
            .unwrap();
        let (att_json, card_json) = (att.as_json(), card.as_json());
        let silent = MockRelay::silent();
        let good = MockRelay::scripted(Duration::ZERO, move |sub, filter| {
            let kinds = filter["kinds"].as_array().cloned().unwrap_or_default();
            let mut frames = Vec::new();
            if kinds.contains(&serde_json::json!(ATTESTATION_KIND)) {
                frames.push(format!("[\"EVENT\",\"{sub}\",{att_json}]"));
            }
            if kinds.contains(&serde_json::json!(CARD_KIND)) {
                frames.push(format!("[\"EVENT\",\"{sub}\",{card_json}]"));
            }
            frames.push(eose_frame(sub));
            frames
        });
        let npub = nostr::ToBech32::to_bech32(&op.public_key()).unwrap();
        let started = std::time::Instant::now();
        let got = rt.block_on(resolve_by_npub(&npub, &[silent.url(), good.url()]));
        assert!(started.elapsed() < Duration::from_secs(12), "took {:?}", started.elapsed());
        assert_eq!(got.expect("resolved").endpoints, vec!["ws://198.51.100.7:6767".to_string()]);
    }

    /// A relay list of nothing but stalled relays ends by `RESOLVE_CAP`.
    #[test]
    fn the_whole_resolve_is_bounded() {
        use crate::test_relays::MockRelay;
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let relays: Vec<MockRelay> = (0..5).map(|_| MockRelay::silent()).collect();
        let urls: Vec<String> = relays.iter().map(MockRelay::url).collect();
        let npub = nostr::ToBech32::to_bech32(&nostr::Keys::generate().public_key()).unwrap();
        let started = std::time::Instant::now();
        assert!(rt.block_on(resolve_by_npub(&npub, &urls)).is_err());
        assert!(started.elapsed() < RESOLVE_CAP + Duration::from_secs(2), "took {:?}", started.elapsed());
    }

    #[tokio::test]
    async fn bad_npub_is_rejected_before_any_network() {
        // PublicKey::parse fails before the relay loop — no network needed.
        assert!(resolve_by_npub("not-an-npub", &[]).await.is_err());
    }
}
