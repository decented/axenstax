//! The NIP-46 request/response link to a known remote signer.
//!
//! DIVERGENCE (fourth, 2026-12-11; see VENDOR.md): rust-nostr 0.44's `NostrConnect`
//! publishes each request with `RelayPool::send_event`, which waits for an `OK` from
//! EVERY relay (up to 10 s each, joined) before it starts reading the reply. One relay
//! that is down, refusing (an HTTP 503) or slow therefore cost 10 s per request, and a
//! sign-in sends three in a row (`connect`, `get_public_key`, `sign_event`): the signer
//! saw the signing request about 20 s after it was asked for, and a join that waits 30 s
//! for it timed out. This link:
//!
//! - takes the reply receiver before anything is sent, so no reply can slip past it;
//! - runs each relay of the session as its own lane, so a relay that hangs, refuses or
//!   drops never holds up another: a lane sends its reply subscription (`REQ`, one fixed
//!   subscription id per link) on the relay's current connection, and sends the request
//!   only once that relay has answered the `REQ` with `EOSE` on that same connection.
//!   A request is never queued on a relay that is not connected (the pool would send a
//!   queued request ahead of its re-subscription after a reconnect, and a fast signer's
//!   reply would be lost to the `limit(0)` filter). If a relay reconnects while a request
//!   is out, its lane subscribes again and sends a fresh copy (same request id);
//! - waits for no relay's `OK`, and takes the first valid reply from any relay;
//! - gives every request a 128-bit random id (rust-nostr's is 32 bits), and accepts a
//!   reply only from the remote signer, with a valid signature, for exactly that id, so a
//!   reply captured from an earlier session with the same app key cannot answer it;
//! - opens the relays once per link and retries only the `connect` request, so a failed
//!   `connect` leaves no extra subscription behind (the subscription is never registered
//!   with the pool; each request's lanes send it themselves under the one id).
//!
//! It asks the signer exactly what `NostrConnect` asked (the same methods, params and
//! connect secret), so nothing about what is signed or the allow list changes.

use std::time::{Duration, Instant};

use nostr::nips::nip46::{NostrConnectMessage, NostrConnectRequest, ResponseResult};
use nostr::prelude::*;
use nostr::secp256k1::rand::RngCore;
use nostr_relay_pool::prelude::{Relay, RelayOptions, RelayPool, RelayPoolNotification};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::OnceCell;

use crate::Error;

/// How often a request's lanes look again at their relays' connections.
const LANE_POLL: Duration = Duration::from_millis(100);

/// A live link to one remote signer over the session's relays.
#[derive(Debug)]
pub(crate) struct Link {
    pool: RelayPool,
    app_keys: Keys,
    remote: PublicKey,
    relays: Vec<RelayUrl>,
    /// The `bunker://` URI's one-shot connect secret (a fresh `pair` only).
    secret: Option<String>,
    timeout: Duration,
    /// The one reply subscription id of this link (every lane's `REQ` uses it, so a new
    /// `REQ` replaces the last one on that relay instead of adding another).
    sub_id: SubscriptionId,
    relay_opts: RelayOptions,
    /// Set once the relays are added and connecting (never redone, whatever `connect` says).
    opened: OnceCell<()>,
    /// Set once `connect` answered (retried by the next request after a failure).
    started: OnceCell<()>,
    user_public_key: OnceCell<PublicKey>,
}

/// Where one relay's lane is for the request in flight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Not connected, or nothing sent on this connection yet.
    Idle,
    /// The `REQ` went out on connection `gen`; waiting for its `EOSE`.
    Subscribing { gen: usize },
    /// The request went out on connection `gen`, after its subscription was active there.
    Sent { gen: usize },
}

struct Lane {
    url: RelayUrl,
    relay: Relay,
    stage: Stage,
}

impl Link {
    pub(crate) fn new(app_keys: Keys, remote: PublicKey, relays: Vec<RelayUrl>, secret: Option<String>, timeout: Duration) -> Self {
        Self::with_relay_options(app_keys, remote, relays, secret, timeout, RelayOptions::default())
    }

    fn with_relay_options(
        app_keys: Keys,
        remote: PublicKey,
        relays: Vec<RelayUrl>,
        secret: Option<String>,
        timeout: Duration,
        relay_opts: RelayOptions,
    ) -> Self {
        Self {
            pool: RelayPool::default(),
            app_keys,
            remote,
            relays,
            secret,
            timeout,
            sub_id: SubscriptionId::generate(),
            relay_opts,
            opened: OnceCell::new(),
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

    /// Add the relays and start connecting to them (without waiting for any). Once per link.
    async fn open(&self) -> Result<(), Error> {
        self.opened
            .get_or_try_init(|| async {
                if self.relays.is_empty() {
                    return Err(Error::Uri("the session names no relay".to_string()));
                }
                for url in &self.relays {
                    self.pool
                        .add_relay(url, self.relay_opts.clone())
                        .await
                        .map_err(|e| Error::Connect(e.to_string()))?;
                }
                // Starts each relay's connection task and returns at once.
                self.pool.connect().await;
                Ok(())
            })
            .await
            .map(|_| ())
    }

    /// Open the relays, then send `connect` as rust-nostr's client did (retried on the next
    /// request if it fails; the relays are not opened again).
    async fn start(&self) -> Result<(), Error> {
        self.open().await?;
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
    /// copy sent again after a reconnect is not taken by a relay as a duplicate).
    fn request_event(&self, msg: &NostrConnectMessage) -> Result<Event, Error> {
        EventBuilder::nostr_connect(&self.app_keys, self.remote, msg.clone())
            .and_then(|b| b.sign_with_keys(&self.app_keys))
            .map_err(|e| Error::Connect(e.to_string()))
    }

    /// Move a lane on: subscribe on a new connection, forget a lost one.
    fn advance(&self, lane: &mut Lane) {
        if !lane.relay.is_connected() {
            lane.stage = Stage::Idle;
            return;
        }
        let gen = lane.relay.stats().success();
        let current = match lane.stage {
            Stage::Idle => false,
            Stage::Subscribing { gen: g } | Stage::Sent { gen: g } => g == gen,
        };
        if !current {
            // A new connection (or none used yet): the subscription must be active on it first.
            lane.stage = match lane.relay.send_msg(ClientMessage::req(self.sub_id.clone(), self.reply_filter())) {
                Ok(()) => Stage::Subscribing { gen },
                Err(_) => Stage::Idle,
            };
        }
    }

    /// The relay answered the `REQ` with `EOSE`: if that is on the lane's current
    /// connection, the subscription is active there, and the request goes out.
    fn on_eose(&self, lane: &mut Lane, msg: &NostrConnectMessage) -> Result<(), Error> {
        let Stage::Subscribing { gen } = lane.stage else { return Ok(()) };
        if !lane.relay.is_connected() || lane.relay.stats().success() != gen {
            return Ok(()); // a stale answer; `advance` subscribes again on the new connection
        }
        let event = self.request_event(msg)?;
        lane.stage = match lane.relay.send_msg(ClientMessage::event(event)) {
            Ok(()) => Stage::Sent { gen },
            Err(_) => Stage::Idle,
        };
        Ok(())
    }

    /// Send `req` and wait for its reply's `result`.
    async fn round_trip(&self, req: NostrConnectRequest) -> Result<String, Error> {
        let id = fresh_request_id();
        let msg = NostrConnectMessage::Request { id: id.clone(), method: req.method(), params: req.params() };
        // The receiver first: nothing is sent before it exists.
        let mut notifications = self.pool.notifications();
        let pool_relays = self.pool.relays().await;
        let mut lanes: Vec<Lane> = self
            .relays
            .iter()
            .filter_map(|url| pool_relays.get(url).map(|relay| Lane { url: url.clone(), relay: relay.clone(), stage: Stage::Idle }))
            .collect();
        if lanes.is_empty() {
            return Err(Error::Connect("no relay of the session is open".to_string()));
        }
        let deadline = Instant::now() + self.timeout;
        loop {
            for lane in &mut lanes {
                self.advance(lane);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Signer("timed out waiting for the signer".to_string()));
            }
            let note = match tokio::time::timeout(left.min(LANE_POLL), notifications.recv()).await {
                Err(_) => continue, // look at the connections again
                Ok(note) => note,
            };
            match note {
                Ok(RelayPoolNotification::Message { relay_url, message: RelayMessage::EndOfStoredEvents(sub) })
                    if *sub == self.sub_id =>
                {
                    if let Some(lane) = lanes.iter_mut().find(|l| l.url == relay_url) {
                        self.on_eose(lane, &msg)?;
                    }
                }
                Ok(RelayPoolNotification::Event { event, .. }) => match read_reply(&event, &self.app_keys, &self.remote, &id) {
                    Some(Reply::Result(result)) => return Ok(result),
                    Some(Reply::Error(e)) => return Err(Error::Signer(e)),
                    None => {}
                },
                Ok(RelayPoolNotification::Shutdown) | Err(RecvError::Closed) => {
                    return Err(Error::Connect("the relay pool closed".to_string()))
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
            }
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

    pub(crate) async fn shutdown(self) {
        self.pool.shutdown().await;
    }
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
    use nostr_relay_pool::prelude::RelayOptions;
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
                return; // the connection drops; the pool reconnects
            }
            let Message::Text(text) = msg else { continue };
            let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text) else { continue };
            let mut out: Vec<Value> = Vec::new();
            match a.first().and_then(Value::as_str) {
                Some("REQ") if a.len() >= 3 => {
                    rig.seen.sub_ids.lock().unwrap().push(a[1].as_str().unwrap_or_default().to_string());
                    subs.retain(|s| *s != a[1]);
                    subs.push(a[1].clone());
                    out.push(json!(["EOSE", a[1]]));
                }
                Some("EVENT") if a.len() == 2 => {
                    let Ok(ev) = Event::from_json(a[1].to_string()) else { continue };
                    out.push(json!(["OK", ev.id.to_hex(), true, ""]));
                    if ev.kind != Kind::NostrConnect {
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
            refuse_first_connect: false,
            replay: None,
        }
    }

    fn link(rig: &Rig, relays: Vec<RelayUrl>) -> Link {
        let opts = RelayOptions::default().retry_interval(Duration::from_millis(200)).adjust_retry_interval(false);
        Link::with_relay_options(Keys::generate(), rig.signer.public_key(), relays, None, Duration::from_secs(8), opts)
    }

    /// Review finding 1: a request is sent on a relay only once its reply subscription is active on that
    /// relay's current connection. The relay drops the first connection as the first message arrives; the
    /// pool reconnects, and the request must not reach the signer there ahead of the subscription (a fast
    /// signer's reply would be lost to `limit(0)`). A relay that hangs holds up nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_request_waits_for_the_subscription_on_the_relays_current_connection() {
        let rig = Arc::new(Rig { drop_first: true, ..rig() });
        let (good, hung) = (listen(rig.clone()).await, hang().await);
        let link = link(&rig, vec![hung, good]);
        let started = Instant::now();
        let key = tokio::time::timeout(Duration::from_secs(9), link.user_public_key()).await.expect("answered").expect("the user's key");
        assert_eq!(key, rig.user.public_key());
        assert!(rig.seen.connections.load(Ordering::SeqCst) >= 2, "the first connection dropped and the pool reconnected");
        assert_eq!(rig.seen.event_before_req.load(Ordering::SeqCst), 0, "no request went out ahead of its subscription");
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
        link.shutdown().await;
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
        let opts = RelayOptions::default().retry_interval(Duration::from_millis(200)).adjust_retry_interval(false);
        let link = Link::with_relay_options(app, rig.signer.public_key(), vec![good], None, Duration::from_secs(8), opts);
        let key = link.user_public_key().await.expect("the user's key");
        assert_eq!(key, rig.user.public_key(), "the replayed reply's key was not taken");
        link.shutdown().await;
    }

    /// Review finding 3: a refused `connect` retried on the next request opens no second subscription:
    /// every `REQ` the link sends carries its one subscription id, and the pool keeps none registered.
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
        assert!(link.pool.subscriptions().await.is_empty(), "nothing registered with the pool to resend");
        link.shutdown().await;
    }
}
