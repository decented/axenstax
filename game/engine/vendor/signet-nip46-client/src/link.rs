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
//! - subscribes for replies on every relay of the session once, before the first request;
//! - takes the reply receiver before it publishes, so no reply can slip past it;
//! - publishes a request to every relay at once WITHOUT waiting for any relay's `OK`
//!   (a relay not connected yet gets it when it connects), so a failing relay never
//!   delays it, and the first reply from any relay is taken;
//! - accepts a reply only from the remote signer, with a valid signature, for its own id.
//!
//! It asks the signer exactly what `NostrConnect` asked (the same methods, params and
//! connect secret), so nothing about what is signed or the allow list changes.

use std::time::Duration;

use nostr::nips::nip46::{NostrConnectMessage, NostrConnectRequest, ResponseResult};
use nostr::prelude::*;
use nostr_relay_pool::prelude::{RelayOptions, RelayPool, RelayPoolNotification, SubscribeOptions};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::OnceCell;

use crate::Error;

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
    /// Set once the relays are added, the reply subscription is open and `connect` answered.
    started: OnceCell<()>,
    user_public_key: OnceCell<PublicKey>,
}

impl Link {
    pub(crate) fn new(app_keys: Keys, remote: PublicKey, relays: Vec<RelayUrl>, secret: Option<String>, timeout: Duration) -> Self {
        Self {
            pool: RelayPool::default(),
            app_keys,
            remote,
            relays,
            secret,
            timeout,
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

    /// Add the relays, start connecting to them (without waiting for any), open the reply
    /// subscription on all of them, then send `connect` as rust-nostr's client did.
    async fn start(&self) -> Result<(), Error> {
        self.started
            .get_or_try_init(|| async {
                if self.relays.is_empty() {
                    return Err(Error::Uri("the session names no relay".to_string()));
                }
                for url in &self.relays {
                    self.pool
                        .add_relay(url, RelayOptions::default())
                        .await
                        .map_err(|e| Error::Connect(e.to_string()))?;
                }
                // Starts each relay's connection task and returns at once.
                self.pool.connect().await;
                let filter = Filter::new().pubkey(self.app_keys.public_key()).kind(Kind::NostrConnect).limit(0);
                // Queued on every relay; a relay sends it when it connects (and again on a reconnect).
                self.pool
                    .subscribe(filter, SubscribeOptions::default())
                    .await
                    .map_err(|e| Error::Connect(e.to_string()))?;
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

    /// Send `req` and wait for its reply's `result`.
    async fn round_trip(&self, req: NostrConnectRequest) -> Result<String, Error> {
        let msg = NostrConnectMessage::request(&req);
        let id = msg.id().to_string();
        let event = EventBuilder::nostr_connect(&self.app_keys, self.remote, msg)
            .and_then(|b| b.sign_with_keys(&self.app_keys))
            .map_err(|e| Error::Connect(e.to_string()))?;
        // The receiver first: a reply can come back before the publish below returns.
        let mut notifications = self.pool.notifications();
        let sent = self
            .pool
            .batch_msg_to(self.relays.iter().cloned(), vec![ClientMessage::event(event)])
            .await
            .map_err(|e| Error::Connect(e.to_string()))?;
        if sent.success.is_empty() {
            return Err(Error::Connect(format!("no relay would take the request: {:?}", sent.failed)));
        }
        let wait = async {
            loop {
                match notifications.recv().await {
                    Ok(RelayPoolNotification::Event { event, .. }) => {
                        match read_reply(&event, &self.app_keys, &self.remote, &id) {
                            Some(Reply::Result(result)) => return Ok(result),
                            Some(Reply::Error(e)) => return Err(Error::Signer(e)),
                            None => {}
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => return Err(Error::Connect("the relay pool closed".to_string())),
                }
            }
        };
        tokio::time::timeout(self.timeout, wait)
            .await
            .map_err(|_| Error::Signer("timed out waiting for the signer".to_string()))?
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
    fn connect_takes_ack_or_the_secret() {
        assert!(connect_accepted("ack", None));
        assert!(connect_accepted("s3cret", Some("s3cret")));
        assert!(!connect_accepted("s3cret", None));
        assert!(!connect_accepted("other", Some("s3cret")));
    }
}
