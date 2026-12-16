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

/// OWNER BOUNDARY (live relay). Open a one-shot subscription for stored events of
/// `kinds` authored by `author_hex`, collecting each event's JSON until EOSE or a
/// ~5s timeout. Returns whatever arrived (empty on connect failure).
pub async fn query_events(relay_url: &str, kinds: &[u16], author_hex: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Ok((ws, _)) = tokio_tungstenite::connect_async(relay_url).await else {
        return out;
    };
    let (mut sink, mut stream) = ws.split();
    let req = query_req("axe-resolve", kinds, author_hex);
    if sink.send(Message::Text(req.into())).await.is_err() {
        return out;
    }
    let _ = tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(Ok(Message::Text(t))) = stream.next().await {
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
/// querying `relays` in order: fetch the attestation, verify it, follow it to the
/// delegate runtime key, fetch the card and verify it ([`resolve_verified`]). A
/// relay whose records do not check resolves nothing; the next relay is tried.
pub async fn resolve_by_npub(
    operator_npub: &str,
    relays: &[String],
) -> Result<ResolvedServer, String> {
    let operator =
        PublicKey::parse(operator_npub).map_err(|e| format!("bad operator npub: {e}"))?;
    // `verify_card` compares the operator in bech32, whatever form the player typed.
    let op_npub = operator.to_bech32().map_err(|e| format!("bad operator npub: {e}"))?;
    let op_hex = operator.to_hex();
    for relay in relays {
        let now = Timestamp::now();
        let atts = parse_events(&query_events(relay, &[ATTESTATION_KIND], &op_hex).await);
        let Some(anchor) = verified_anchor(&operator, &atts, now) else {
            continue; // no signed anchor on this relay — try the next
        };
        let Some(runtime) = parse_server_pubkey(&anchor) else { continue };
        let cards = parse_events(&query_events(relay, &[CARD_KIND], &runtime.to_hex()).await);
        if let Ok(mut resolved) = resolve_verified(&op_npub, &anchor, &cards, now) {
            resolved.operator_npub = operator_npub.to_string();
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
