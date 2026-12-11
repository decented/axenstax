//! The NIP-46 request/response link to a known remote signer.
//!
//! DIVERGENCE (fourth, 2026-12-11; see VENDOR.md): rust-nostr 0.44's `NostrConnect`
//! publishes each request with `RelayPool::send_event`, which waits for an `OK` from
//! EVERY relay (up to 10 s each, joined) before it starts reading the reply. One relay
//! that is down, refusing (an HTTP 503) or slow therefore cost 10 s per request, and a
//! sign-in sends three in a row (`connect`, `get_public_key`, `sign_event`): the signer
//! saw the signing request about 20 s after it was asked for, and a join that waits 30 s
//! for it timed out. This link does not use a relay pool at all. For each request:
//!
//! - every relay of the session is its own lane, run at the same time as the others, and
//!   the first valid reply from any lane is taken; a lane that hangs, refuses or drops
//!   holds up no other, and no lane waits for any `OK`;
//! - a lane opens its own WebSocket, sends the reply subscription (`REQ`) on it, and sends
//!   the request on that SAME socket only after that socket answered the `REQ` with `EOSE`
//!   (the reply filter is `limit(0)`, so a reply sent before the subscription was active
//!   would be lost). Nothing is queued across sockets: what was sent on a socket that
//!   drops goes with it, and the lane starts again on a new socket (subscription, `EOSE`,
//!   then a fresh copy of the request, same request id). Readiness and replies are read
//!   from the lane's own socket, never from a buffer shared with other relays;
//! - every request gets a 128-bit random id (rust-nostr's is 32 bits), and a reply is
//!   accepted only from the remote signer, with a valid signature, for exactly that id, so
//!   a reply captured from an earlier session with the same app key cannot answer it;
//! - `connect` is sent once per link and retried alone if it fails; each `REQ` uses the
//!   link's one subscription id, so nothing accumulates.
//!
//! It asks the signer exactly what `NostrConnect` asked (the same methods, params and
//! connect secret), so nothing about what is signed or the allow list changes.

use std::time::Duration;

use futures_util::stream::FuturesUnordered;
use futures_util::{SinkExt, StreamExt};
use nostr::nips::nip46::{NostrConnectMessage, NostrConnectRequest, ResponseResult};
use nostr::prelude::*;
use nostr::secp256k1::rand::RngCore;
use tokio::sync::OnceCell;
use tokio_tungstenite::tungstenite::Message;

use crate::Error;

/// How long a lane waits for a relay's WebSocket to open.
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a lane waits before trying a relay again after its socket failed or closed.
const RETRY_AFTER: Duration = Duration::from_millis(500);

/// A live link to one remote signer over the session's relays.
#[derive(Debug)]
pub(crate) struct Link {
    app_keys: Keys,
    remote: PublicKey,
    relays: Vec<RelayUrl>,
    /// The `bunker://` URI's one-shot connect secret (a fresh `pair` only).
    secret: Option<String>,
    timeout: Duration,
    /// The one reply subscription id of this link.
    sub_id: SubscriptionId,
    /// Set once `connect` answered (retried by the next request after a failure).
    started: OnceCell<()>,
    user_public_key: OnceCell<PublicKey>,
}

impl Link {
    pub(crate) fn new(app_keys: Keys, remote: PublicKey, relays: Vec<RelayUrl>, secret: Option<String>, timeout: Duration) -> Self {
        Self {
            app_keys,
            remote,
            relays,
            secret,
            timeout,
            sub_id: SubscriptionId::generate(),
            started: OnceCell::new(),
            user_public_key: OnceCell::new(),
        }
    }

    pub(crate) fn remote(&self) -> PublicKey {
        self.remote
    }

    pub(crate) fn relays(&self) -> &[RelayUrl] {
        &self.relays
    }

    /// The app (client) keys this link signs its requests with.
    #[cfg(test)]
    pub(crate) fn local_keys(&self) -> &Keys {
        &self.app_keys
    }

    fn reply_filter(&self) -> Filter {
        Filter::new().pubkey(self.app_keys.public_key()).kind(Kind::NostrConnect).limit(0)
    }

    /// Send `connect` as rust-nostr's client did, once per link (retried by the next
    /// request if it fails).
    async fn start(&self) -> Result<(), Error> {
        self.started
            .get_or_try_init(|| async {
                let req = NostrConnectRequest::Connect { remote_signer_public_key: self.remote, secret: self.secret.clone() };
                let result = self.round_trip(req).await?;
                if connect_accepted(&result, self.secret.as_deref()) {
                    Ok(())
                } else {
                    Err(Error::Signer(format!("unexpected connect reply: {result}")))
                }
            })
            .await
            .map(|_| ())
    }

    /// The request event for `msg`, built afresh (a new encryption, so a new event id: a
    /// copy sent again on a new socket is not taken by a relay as a duplicate).
    fn request_event(&self, msg: &NostrConnectMessage) -> Option<Event> {
        EventBuilder::nostr_connect(&self.app_keys, self.remote, msg.clone()).and_then(|b| b.sign_with_keys(&self.app_keys)).ok()
    }

    /// One socket of a lane: subscribe, wait for this socket's `EOSE`, send the request on
    /// this socket, then read this socket for the reply. `None` when the socket failed,
    /// closed or the relay closed the subscription.
    async fn lane_once(&self, url: &RelayUrl, msg: &NostrConnectMessage, id: &str) -> Option<Reply> {
        let (mut ws, _) = tokio::time::timeout(OPEN_TIMEOUT, tokio_tungstenite::connect_async(url.as_str())).await.ok()?.ok()?;
        let req = ClientMessage::req(self.sub_id.clone(), self.reply_filter());
        ws.send(Message::Text(req.as_json().into())).await.ok()?;
        let mut sent = false;
        while let Some(frame) = ws.next().await {
            let text = match frame.ok()? {
                Message::Text(t) => t,
                Message::Close(_) => return None,
                _ => continue,
            };
            let Ok(message) = RelayMessage::from_json(text.as_str()) else { continue };
            match message {
                RelayMessage::EndOfStoredEvents(sub) if *sub == self.sub_id && !sent => {
                    // The subscription is active on this socket: the request goes out on it.
                    let event = self.request_event(msg)?;
                    ws.send(Message::Text(ClientMessage::event(event).as_json().into())).await.ok()?;
                    sent = true;
                }
                RelayMessage::Event { subscription_id, event } if *subscription_id == self.sub_id => {
                    if let Some(reply) = read_reply(&event, &self.app_keys, &self.remote, id) {
                        return Some(reply);
                    }
                }
                RelayMessage::Closed { subscription_id, .. } if *subscription_id == self.sub_id => return None,
                _ => {}
            }
        }
        None
    }

    /// One relay's lane: new sockets until one brings the reply (the request's overall
    /// timeout ends it otherwise).
    async fn lane(&self, url: &RelayUrl, msg: &NostrConnectMessage, id: &str) -> Reply {
        loop {
            if let Some(reply) = self.lane_once(url, msg, id).await {
                return reply;
            }
            tokio::time::sleep(RETRY_AFTER).await;
        }
    }

    /// Send `req` and wait for its reply's `result`.
    async fn round_trip(&self, req: NostrConnectRequest) -> Result<String, Error> {
        if self.relays.is_empty() {
            return Err(Error::Uri("the session names no relay".to_string()));
        }
        let id = fresh_request_id();
        let msg = NostrConnectMessage::Request { id: id.clone(), method: req.method(), params: req.params() };
        let mut lanes: FuturesUnordered<_> = self.relays.iter().map(|url| self.lane(url, &msg, &id)).collect();
        match tokio::time::timeout(self.timeout, lanes.next()).await {
            Ok(Some(Reply::Result(result))) => Ok(result),
            Ok(Some(Reply::Error(e))) => Err(Error::Signer(e)),
            Ok(None) | Err(_) => Err(Error::Signer("timed out waiting for the signer".to_string())),
        }
    }

    /// Send `req` (after starting the link) and parse its reply for its method.
    pub(crate) async fn request(&self, req: NostrConnectRequest) -> Result<ResponseResult, Error> {
        self.start().await?;
        let method = req.method();
        let result = self.round_trip(req).await?;
        ResponseResult::parse(method, result).map_err(|e| Error::Signer(e.to_string()))
    }

    /// The user's public key, asked of the signer once.
    pub(crate) async fn user_public_key(&self) -> Result<PublicKey, Error> {
        self.user_public_key
            .get_or_try_init(|| async {
                self.request(NostrConnectRequest::GetPublicKey)
                    .await?
                    .to_get_public_key()
                    .map_err(|e| Error::Signer(e.to_string()))
            })
            .await
            .copied()
    }

    /// Nothing outlives a request (each lane's sockets close with it).
    pub(crate) async fn shutdown(self) {}
}

/// A request id: 128 random bits, hex. rust-nostr's is one random `u32`, and a reply
/// captured from an earlier session with the same app key would answer a later request
/// that happened to draw the same id.
fn fresh_request_id() -> String {
    let mut bytes = [0u8; 16];
    nostr::secp256k1::rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// rust-nostr's acceptance rule for a `connect` reply: `ack`, or the secret echoed.
fn connect_accepted(result: &str, secret: Option<&str>) -> bool {
    result == "ack" || secret.is_some_and(|s| result == s)
}

/// What a relay event means for the request `id`.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    Result(String),
    Error(String),
}

/// `event` read as the remote signer's reply to request `id`: from `remote`, validly signed,
/// decrypting for `app_keys` to a response with this id. Anything else is `None` (relays can
/// carry junk, other replies and copies, and none of it may end the wait). An `auth_url`
/// reply is not an answer either: the signer answers again once the user has acted.
fn read_reply(event: &Event, app_keys: &Keys, remote: &PublicKey, id: &str) -> Option<Reply> {
    if event.kind != Kind::NostrConnect || event.pubkey != *remote || event.verify().is_err() {
        return None;
    }
    let plaintext = nip44::decrypt(app_keys.secret_key(), &event.pubkey, &event.content).ok()?;
    match NostrConnectMessage::from_json(plaintext).ok()? {
        NostrConnectMessage::Response { id: got, result, error } if got == id => {
            if result.as_deref() == Some("auth_url") {
                return None;
            }
            match (error.filter(|e| !e.is_empty()), result) {
                (Some(e), _) => Some(Reply::Error(e)),
                (None, Some(r)) => Some(Reply::Result(r)),
                (None, None) => None,
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(from: &Keys, to: &Keys, json: &str) -> Event {
        EventBuilder::new(Kind::NostrConnect, nip44::encrypt(from.secret_key(), &to.public_key(), json, nip44::Version::default()).unwrap())
            .tag(Tag::public_key(to.public_key()))
            .sign_with_keys(from)
            .unwrap()
    }

    #[test]
    fn only_the_signers_reply_to_this_request_is_taken() {
        let (app, signer, stranger) = (Keys::generate(), Keys::generate(), Keys::generate());
        let ok = reply(&signer, &app, r#"{"id":"7","result":"ack"}"#);
        assert_eq!(read_reply(&ok, &app, &signer.public_key(), "7"), Some(Reply::Result("ack".into())));
        assert_eq!(read_reply(&ok, &app, &signer.public_key(), "8"), None, "another request's reply");
        let forged = reply(&stranger, &app, r#"{"id":"7","result":"ack"}"#);
        assert_eq!(read_reply(&forged, &app, &signer.public_key(), "7"), None, "not from the signer");
        let refused = reply(&signer, &app, r#"{"id":"7","result":null,"error":"denied"}"#);
        assert_eq!(read_reply(&refused, &app, &signer.public_key(), "7"), Some(Reply::Error("denied".into())));
        let auth = reply(&signer, &app, r#"{"id":"7","result":"auth_url","error":"https://example.invalid"}"#);
        assert_eq!(read_reply(&auth, &app, &signer.public_key(), "7"), None, "auth_url is not the answer");
    }

    #[test]
    fn a_request_id_is_128_random_bits() {
        let (a, b) = (fresh_request_id(), fresh_request_id());
        assert_eq!(a.len(), 32);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    #[test]
    fn connect_takes_ack_or_the_secret() {
        assert!(connect_accepted("ack", None));
        assert!(connect_accepted("s3cret", Some("s3cret")));
        assert!(!connect_accepted("s3cret", None));
        assert!(!connect_accepted("other", Some("s3cret")));
    }
}

/// Loopback fake relays (review of 2026-12-11): a relay that drops its first connection, a relay
/// that never answers, a signer that refuses the first `connect`, and a replayed earlier reply.
#[cfg(test)]
mod relay_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use futures_util::{SinkExt, StreamExt};
    use nostr::nips::nip46::{NostrConnectMessage, NostrConnectRequest};
    use nostr::prelude::*;
    use serde_json::{json, Value};
    use tokio_tungstenite::tungstenite::Message;

    use super::Link;

    /// What the fake relay saw, over all its connections.
    #[derive(Default)]
    struct Seen {
        connections: AtomicUsize,
        /// A request reached the signer on a connection where no `REQ` had come first.
        event_before_req: AtomicUsize,
        sub_ids: Mutex<Vec<String>>,
        connects: AtomicUsize,
    }

    struct Rig {
        signer: Keys,
        user: Keys,
        seen: Seen,
        /// Close the first connection when its first message arrives.
        drop_first: bool,
        /// On the first connection, answer the `REQ` with `EOSE` and close at once.
        drop_after_eose: bool,
        /// Answer each `REQ` with this many junk events before its `EOSE`.
        flood: usize,
        /// Never answer a request.
        mute: bool,
        /// Refuse the first `connect`.
        refuse_first_connect: bool,
        /// Before answering `get_public_key`, replay this earlier reply (another id, another key).
        replay: Option<Event>,
    }

    fn reply_event(signer: &Keys, to: &PublicKey, id: &str, result: &str) -> Value {
        let reply = json!({ "id": id, "result": result, "error": null }).to_string();
        let content = nip44::encrypt(signer.secret_key(), to, reply, nip44::Version::default()).unwrap();
        let ev = EventBuilder::new(Kind::NostrConnect, content).tag(Tag::public_key(*to)).sign_with_keys(signer).unwrap();
        serde_json::from_str(&ev.as_json()).unwrap()
    }

    async fn serve(sock: tokio::net::TcpStream, rig: Arc<Rig>) {
        let Ok(mut ws) = tokio_tungstenite::accept_async(sock).await else { return };
        let n = rig.seen.connections.fetch_add(1, Ordering::SeqCst);
        let mut subs: Vec<Value> = Vec::new();
        while let Some(Ok(msg)) = ws.next().await {
            if rig.drop_first && n == 0 {
                return; // the connection drops; the lane opens a new one
            }
            let Message::Text(text) = msg else { continue };
            let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text) else { continue };
            let mut out: Vec<Value> = Vec::new();
            match a.first().and_then(Value::as_str) {
                Some("REQ") if a.len() >= 3 => {
                    rig.seen.sub_ids.lock().unwrap().push(a[1].as_str().unwrap_or_default().to_string());
                    subs.retain(|s| *s != a[1]);
                    subs.push(a[1].clone());
                    if rig.flood > 0 {
                        let junk = Keys::generate();
                        let ev = EventBuilder::new(Kind::TextNote, "noise").sign_with_keys(&junk).unwrap();
                        let ev: Value = serde_json::from_str(&ev.as_json()).unwrap();
                        for _ in 0..rig.flood {
                            out.push(json!(["EVENT", a[1], ev]));
                        }
                    }
                    out.push(json!(["EOSE", a[1]]));
                    if rig.drop_after_eose && n == 0 {
                        for frame in out {
                            let _ = ws.send(Message::Text(frame.to_string().into())).await;
                        }
                        return; // closed right after its EOSE, before the request can arrive
                    }
                }
                Some("EVENT") if a.len() == 2 => {
                    let Ok(ev) = Event::from_json(a[1].to_string()) else { continue };
                    out.push(json!(["OK", ev.id.to_hex(), true, ""]));
                    if ev.kind != Kind::NostrConnect {
                        continue;
                    }
                    if rig.mute {
                        continue;
                    }
                    if subs.is_empty() {
                        // A fast signer answers now, and with no subscription here the answer is lost.
                        rig.seen.event_before_req.fetch_add(1, Ordering::SeqCst);
                    }
                    let plain = nip44::decrypt(rig.signer.secret_key(), &ev.pubkey, &ev.content).expect("decrypt");
                    let msg = NostrConnectMessage::from_json(plain).expect("a NIP-46 message");
                    let id = msg.id().to_string();
                    let mut replies = Vec::new();
                    match msg.to_request().expect("a request") {
                        NostrConnectRequest::Connect { .. } => {
                            if rig.refuse_first_connect && rig.seen.connects.fetch_add(1, Ordering::SeqCst) == 0 {
                                let reply = json!({ "id": id, "result": null, "error": "not yet" }).to_string();
                                let content = nip44::encrypt(rig.signer.secret_key(), &ev.pubkey, reply, nip44::Version::default()).unwrap();
                                let e = EventBuilder::new(Kind::NostrConnect, content).tag(Tag::public_key(ev.pubkey)).sign_with_keys(&rig.signer).unwrap();
                                replies.push(serde_json::from_str(&e.as_json()).unwrap());
                            } else {
                                replies.push(reply_event(&rig.signer, &ev.pubkey, &id, "ack"));
                            }
                        }
                        NostrConnectRequest::GetPublicKey => {
                            if let Some(old) = &rig.replay {
                                replies.push(serde_json::from_str(&old.as_json()).unwrap());
                            }
                            replies.push(reply_event(&rig.signer, &ev.pubkey, &id, &rig.user.public_key().to_hex()));
                        }
                        other => panic!("the test signer was asked {other:?}"),
                    }
                    for r in replies {
                        for sub in &subs {
                            out.push(json!(["EVENT", sub, r]));
                        }
                    }
                }
                _ => {}
            }
            for frame in out {
                if ws.send(Message::Text(frame.to_string().into())).await.is_err() {
                    return;
                }
            }
        }
    }

    async fn listen(rig: Arc<Rig>) -> RelayUrl {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((sock, _)) = listener.accept().await {
                tokio::spawn(serve(sock, rig.clone()));
            }
        });
        RelayUrl::parse(&url).unwrap()
    }

    /// A relay that accepts the connection and never says anything.
    async fn hang() -> RelayUrl {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((sock, _)) = listener.accept().await {
                held.push(sock);
            }
        });
        RelayUrl::parse(&url).unwrap()
    }

    fn rig() -> Rig {
        Rig {
            signer: Keys::generate(),
            user: Keys::generate(),
            seen: Seen::default(),
            drop_first: false,
            drop_after_eose: false,
            flood: 0,
            mute: false,
            refuse_first_connect: false,
            replay: None,
        }
    }

    fn link(rig: &Rig, relays: Vec<RelayUrl>) -> Link {
        Link::new(Keys::generate(), rig.signer.public_key(), relays, None, Duration::from_secs(8))
    }

    /// Review finding 1: a request is sent on a relay only once its reply subscription is active on that
    /// relay's current connection. The relay drops the first connection as the first message arrives; the
    /// lane opens a new socket, and the request must not reach the signer there ahead of the subscription (a fast
    /// signer's reply would be lost to `limit(0)`). A relay that hangs holds up nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_request_waits_for_the_subscription_on_the_relays_current_connection() {
        let rig = Arc::new(Rig { drop_first: true, ..rig() });
        let (good, hung) = (listen(rig.clone()).await, hang().await);
        let link = link(&rig, vec![hung, good]);
        let started = Instant::now();
        let key = tokio::time::timeout(Duration::from_secs(9), link.user_public_key()).await.expect("answered").expect("the user's key");
        assert_eq!(key, rig.user.public_key());
        assert!(rig.seen.connections.load(Ordering::SeqCst) >= 2, "the first connection dropped and the lane opened another");
        assert_eq!(rig.seen.event_before_req.load(Ordering::SeqCst), 0, "no request went out ahead of its subscription");
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
        link.shutdown().await;
    }

    /// Second review, finding 1: a relay answers the `REQ` with `EOSE` and drops the socket at once. The
    /// request sent on that socket goes nowhere else; the lane's next socket subscribes, gets its own
    /// `EOSE`, and only then carries a fresh copy, so the signer never sees it ahead of a subscription.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_socket_that_drops_after_its_eose_takes_its_request_with_it() {
        let rig = Arc::new(Rig { drop_after_eose: true, ..rig() });
        let good = listen(rig.clone()).await;
        let link = link(&rig, vec![good]);
        let key = tokio::time::timeout(Duration::from_secs(9), link.user_public_key()).await.expect("answered").expect("the user's key");
        assert_eq!(key, rig.user.public_key());
        assert!(rig.seen.connections.load(Ordering::SeqCst) >= 2, "the first socket dropped");
        assert_eq!(rig.seen.event_before_req.load(Ordering::SeqCst), 0, "no request reached a socket before its REQ");
    }

    /// Second review, finding 2: one relay floods the link with events; another relay's readiness is read
    /// from its own socket, so it is never lost in a buffer shared with the flood, and the answer comes
    /// at once.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_flooding_relay_does_not_hide_another_relays_eose() {
        let good = Arc::new(rig());
        let flood = Arc::new(Rig { flood: 20_000, mute: true, signer: good.signer.clone(), ..rig() });
        let (noisy, quiet) = (listen(flood.clone()).await, listen(good.clone()).await);
        let link = link(&good, vec![noisy, quiet]);
        let started = Instant::now();
        let key = tokio::time::timeout(Duration::from_secs(9), link.user_public_key()).await.expect("answered").expect("the user's key");
        assert_eq!(key, good.user.public_key());
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
    }

    /// Review finding 2: a reply to an earlier request, captured and replayed under the same app key,
    /// answers nothing: a request id is 128 random bits and a reply must carry exactly it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_replayed_earlier_reply_answers_nothing() {
        let mut r = rig();
        let app = Keys::generate();
        let stranger = Keys::generate();
        // An earlier session's reply, from the real signer, with a 32-bit-style id and another key.
        let old: Event = Event::from_json(reply_event(&r.signer, &app.public_key(), "7", &stranger.public_key().to_hex()).to_string()).unwrap();
        r.replay = Some(old);
        let rig = Arc::new(r);
        let good = listen(rig.clone()).await;
        let link = Link::new(app, rig.signer.public_key(), vec![good], None, Duration::from_secs(8));
        let key = link.user_public_key().await.expect("the user's key");
        assert_eq!(key, rig.user.public_key(), "the replayed reply's key was not taken");
        link.shutdown().await;
    }

    /// Review finding 3: a refused `connect` retried on the next request opens no second subscription:
    /// every `REQ` the link sends carries its one subscription id.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_retried_connect_keeps_one_subscription() {
        let rig = Arc::new(Rig { refuse_first_connect: true, ..rig() });
        let good = listen(rig.clone()).await;
        let link = link(&rig, vec![good]);
        assert!(link.user_public_key().await.is_err(), "the first connect is refused");
        let key = link.user_public_key().await.expect("the retried connect is accepted");
        assert_eq!(key, rig.user.public_key());
        let ids = rig.seen.sub_ids.lock().unwrap().clone();
        assert!(ids.len() >= 2, "a REQ per request: {ids:?}");
        assert!(ids.iter().all(|i| *i == ids[0]), "one subscription id: {ids:?}");
        link.shutdown().await;
    }
}
