#![cfg(not(target_arch = "wasm32"))]
//! Native npub→address resolution: fetch the operator's attestation + the
//! delegate's card from relays and feed the cross-platform selection core
//! ([`crate::server_resolve`]).
//!
//! **Owner boundary:** the websocket round-trips ([`query_events`],
//! [`resolve_by_npub`]) need a live relay and are verified by the owner. The
//! pure pieces are tested here and elsewhere: the REQ builder in
//! [`crate::server_identity::admin_relay`], the selection logic in
//! [`crate::server_resolve`], and the signature checks ([`verified_anchor`],
//! [`resolve_verified`]).
//!
//! A relay is not trusted (2026-12 security review): an endpoint is taken only
//! from a card the operator's attested runtime key signed, under an attestation
//! the operator signed. A forged or unsigned record resolves nothing, so the
//! player's signed join is never sent to an address a relay chose. The
//! connect-time join proof is still checked as well.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

use crate::server_identity::admin_relay::{parse_relay_frame, query_req, RelayFrame};
use nostr::{Event, JsonUtil, PublicKey, Timestamp, ToBech32};

use crate::server_identity::attestation::{parse_server_pubkey, verify, ATTESTATION_KIND};
use crate::server_identity::server_card::{verify_card, CARD_KIND};
use crate::server_resolve::{ResolveError, ResolvedServer};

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

/// Parse relay answers as full Nostr events (an answer that is not one is dropped).
pub(crate) fn parse_events(events_json: &[String]) -> Vec<Event> {
    events_json.iter().filter_map(|j| Event::from_json(j).ok()).collect()
}

/// The newest attestation in `attestations` that the operator signed for a server runtime key
/// and that is valid at `now`. A record whose signature, author, role or window does not check
/// is skipped, so it can neither name the runtime key nor hide a genuine older one.
pub(crate) fn verified_anchor(operator: &PublicKey, attestations: &[Event], now: Timestamp) -> Option<Event> {
    attestations
        .iter()
        .filter(|e| e.pubkey == *operator)
        .filter(|e| {
            let Some(server) = parse_server_pubkey(e) else { return false };
            matches!(verify(e, &server, now), Ok(att) if att.role.is_none() && att.operator == *operator)
        })
        .max_by_key(|e| e.created_at)
        .cloned()
}

/// The server to dial, from the newest card in `cards` that [`verify_card`] accepts under the
/// verified `anchor`: signed by the attested runtime key, naming the operator. The endpoints come
/// only from that signed card.
pub(crate) fn resolve_verified(
    operator_npub: &str,
    anchor: &Event,
    cards: &[Event],
    now: Timestamp,
) -> Result<ResolvedServer, ResolveError> {
    let view = cards
        .iter()
        .filter_map(|c| verify_card(c, anchor, operator_npub, now).ok().map(|v| (c.created_at, v)))
        .max_by_key(|(at, _)| *at)
        .map(|(_, v)| v)
        .ok_or(ResolveError::NoCard)?;
    let card = view.card;
    if card.endpoints.is_empty() {
        return Err(ResolveError::NoEndpoint);
    }
    Ok(ResolvedServer {
        endpoints: card.endpoints,
        name: card.name,
        about: card.about,
        region: card.region,
        players_cur: card.players_cur,
        players_max: card.players_max,
        protocol: card.protocol,
        privacy: card.privacy,
        operator_npub: operator_npub.to_string(),
    })
}

/// OWNER BOUNDARY (live relay). Resolve an operator npub to a live server by
/// querying every relay in `relays` at once: on each, fetch the attestation, verify it, follow it to the
/// delegate runtime key, fetch the card and verify it ([`resolve_verified`]). The first relay whose records
/// check wins; a relay whose records do not check resolves nothing (fix round 2, R1-L2: in parallel, so
/// slow relays early in the list no longer use up the bound before a healthy one is asked).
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
    let operator =
        PublicKey::parse(operator_npub).map_err(|e| format!("bad operator npub: {e}"))?;
    // `verify_card` compares the operator in bech32, whatever form the player typed.
    let op_npub = operator.to_bech32().map_err(|e| format!("bad operator npub: {e}"))?;
    let op_hex = operator.to_hex();
    let tries: Vec<_> = relays
        .iter()
        .map(|relay| Box::pin(resolve_on(relay, &operator, &op_npub, &op_hex)))
        .collect();
    if tries.is_empty() {
        return Err(format!("could not resolve {operator_npub} on any relay"));
    }
    match futures_util::future::select_ok(tries).await {
        Ok((mut resolved, _rest)) => {
            resolved.operator_npub = operator_npub.to_string();
            Ok(resolved)
        }
        Err(()) => Err(format!("could not resolve {operator_npub} on any relay")),
    }
}

/// One relay's answer: its verified anchor and the card under it, or `Err` when either is missing or does
/// not check.
async fn resolve_on(relay: &str, operator: &PublicKey, op_npub: &str, op_hex: &str) -> Result<ResolvedServer, ()> {
    let now = Timestamp::now();
    let atts = parse_events(&query_events(relay, &[ATTESTATION_KIND], op_hex).await);
    let anchor = verified_anchor(operator, &atts, now).ok_or(())?;
    let runtime = parse_server_pubkey(&anchor).ok_or(())?;
    let cards = parse_events(&query_events(relay, &[CARD_KIND], &runtime.to_hex()).await);
    resolve_verified(op_npub, &anchor, &cards, now).map_err(|_| ())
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

    /// Fix round 2 (R1-L2): the relays are asked at once, so four stalled relays ahead of a healthy one (each
    /// holding its connect for `CONNECT_CAP`, 12 s in turn, past `RESOLVE_CAP`) no longer use up the bound.
    #[test]
    fn stalled_relays_ahead_of_a_healthy_one_do_not_use_up_the_bound() {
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
                Tag::parse(["endpoint", "ws://198.51.100.8:6767"]).unwrap(),
                Tag::parse(["name", "Test"]).unwrap(),
            ])
            .sign_with_keys(&runtime)
            .unwrap();
        let (att_json, card_json) = (att.as_json(), card.as_json());
        let silent: Vec<MockRelay> = (0..4).map(|_| MockRelay::silent()).collect();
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
        let mut urls: Vec<String> = silent.iter().map(MockRelay::url).collect();
        urls.push(good.url());
        let npub = nostr::ToBech32::to_bech32(&op.public_key()).unwrap();
        let started = std::time::Instant::now();
        let got = rt.block_on(resolve_by_npub(&npub, &urls));
        assert!(started.elapsed() < CONNECT_CAP, "took {:?}", started.elapsed());
        assert_eq!(got.expect("resolved").endpoints, vec!["ws://198.51.100.8:6767".to_string()]);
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

    /// A signed attestation and card for `op`, and the runtime key's `Keys`.
    async fn signed_pair(op: &nostr::Keys) -> (Event, Event) {
        use nostr::{EventBuilder, Kind, Tag};
        let runtime = nostr::Keys::generate();
        let att = crate::server_identity::attestation::mint_attestation(
            op,
            &runtime.public_key(),
            Timestamp::from(0),
            Timestamp::from(u64::MAX >> 1),
            &[CARD_KIND],
            "W",
            None,
        )
        .await
        .unwrap();
        let card = EventBuilder::new(Kind::Custom(CARD_KIND), "")
            .tags([
                Tag::parse(["d", "server"]).unwrap(),
                Tag::parse(["op", &op.public_key().to_hex()]).unwrap(),
                Tag::parse(["endpoint", "wss://play.example.org/ws"]).unwrap(),
                Tag::parse(["name", "Ivy's server"]).unwrap(),
            ])
            .sign_with_keys(&runtime)
            .unwrap();
        (att, card)
    }

    /// The same event with its signature replaced by zeros (a relay's forgery).
    fn forged(e: &Event) -> Event {
        let mut v: serde_json::Value = serde_json::from_str(&e.as_json()).unwrap();
        v["sig"] = serde_json::Value::String("0".repeat(128));
        Event::from_json(v.to_string()).unwrap()
    }

    /// 2026-12 security review: records with the right authors and tags but no valid signature
    /// resolve nothing, so no signed join is sent to an endpoint a relay chose. Control: the
    /// genuine records resolve to the signed endpoint.
    #[tokio::test]
    async fn forged_records_resolve_nothing() {
        let op = nostr::Keys::generate();
        let npub = op.public_key().to_bech32().unwrap();
        let now = Timestamp::now();
        let (att, card) = signed_pair(&op).await;

        let anchor = verified_anchor(&op.public_key(), std::slice::from_ref(&att), now).unwrap();
        let ok = resolve_verified(&npub, &anchor, std::slice::from_ref(&card), now).unwrap();
        assert_eq!(ok.endpoints, ["wss://play.example.org/ws"], "control: the signed card resolves");

        assert_eq!(verified_anchor(&op.public_key(), &[forged(&att)], now), None, "a forged attestation");
        assert_eq!(resolve_verified(&npub, &anchor, &[forged(&card)], now), Err(ResolveError::NoCard), "a forged card");
        // A card signed by some other key, naming the operator, under the genuine anchor.
        let (_, stranger_card) = signed_pair(&op).await;
        assert_eq!(resolve_verified(&npub, &anchor, &[stranger_card], now), Err(ResolveError::NoCard));
        // A newer forged attestation does not hide the genuine one.
        let mut newer = forged(&att);
        newer.created_at = Timestamp::from(att.created_at.as_secs() + 60);
        assert_eq!(verified_anchor(&op.public_key(), &[att.clone(), newer], now), Some(att));
    }
}
