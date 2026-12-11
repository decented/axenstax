//! Device check 2026-12-11: phones joining through a web signer timed out. The signer saw the join's
//! signing request about 20 s after the join asked for it: rust-nostr's NIP-46 client waited for an `OK`
//! from every relay of the session (10 s each) before it read a reply, and a sign-in is three requests in
//! a row (`connect`, `get_public_key`, `sign_event`), so one relay that is down cost 20 s before the
//! signing request went out. The vendored client's link (`signet-nip46-client`, `link.rs`) publishes to
//! every relay at once without waiting for any, and takes the first reply from any of them.
//!
//! Three loopback relays: one accepts the connection and never answers, one refuses it with an HTTP 503,
//! and one carries the traffic to a fake signer that answers at once.
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use nostr::nips::nip46::{NostrConnectMessage, NostrConnectRequest};
use nostr::prelude::*;
use serde_json::{json, Value};
use signet_nip46_client::{BunkerSession, PersistedSession, SessionOptions};
use tokio::io::AsyncWriteExt;
use tokio_tungstenite::tungstenite::Message;

/// The fake signer's answer to one request, as the JSON `result`.
fn answer(req: NostrConnectRequest, user: &Keys) -> String {
    match req {
        NostrConnectRequest::Connect { .. } => "ack".to_string(),
        NostrConnectRequest::GetPublicKey => user.public_key().to_hex(),
        NostrConnectRequest::SignEvent(unsigned) => unsigned.sign_with_keys(user).expect("sign").as_json(),
        other => panic!("the test signer was asked {other:?}"),
    }
}

/// A relay that is also the signer's: it answers REQ with EOSE, EVENT with OK, and a NIP-46 request
/// addressed to `signer` with the signer's reply, sent to every subscription on this connection.
async fn serve_signer(sock: tokio::net::TcpStream, signer: Arc<Keys>, user: Arc<Keys>) {
    let Ok(mut ws) = tokio_tungstenite::accept_async(sock).await else { return };
    let mut subs: Vec<Value> = Vec::new();
    while let Some(Ok(msg)) = ws.next().await {
        let Message::Text(text) = msg else { continue };
        let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&text) else { continue };
        let mut out: Vec<Value> = Vec::new();
        match a.first().and_then(Value::as_str) {
            Some("REQ") if a.len() >= 3 => {
                subs.push(a[1].clone());
                out.push(json!(["EOSE", a[1]]));
            }
            Some("EVENT") if a.len() == 2 => {
                let Ok(ev) = Event::from_json(a[1].to_string()) else { continue };
                out.push(json!(["OK", ev.id.to_hex(), true, ""]));
                let to_signer = ev.tags.iter().any(|t| t.as_slice().get(1).is_some_and(|p| *p == signer.public_key().to_hex()));
                if ev.kind == Kind::NostrConnect && to_signer {
                    let plain = nip44::decrypt(signer.secret_key(), &ev.pubkey, &ev.content).expect("decrypt");
                    let msg = NostrConnectMessage::from_json(plain).expect("a NIP-46 message");
                    let id = msg.id().to_string();
                    let result = answer(msg.to_request().expect("a request"), &user);
                    let reply = json!({ "id": id, "result": result, "error": null }).to_string();
                    let content = nip44::encrypt(signer.secret_key(), &ev.pubkey, reply, nip44::Version::default()).unwrap();
                    let back = EventBuilder::new(Kind::NostrConnect, content).tag(Tag::public_key(ev.pubkey)).sign_with_keys(&signer).unwrap();
                    let back: Value = serde_json::from_str(&back.as_json()).unwrap();
                    for sub in &subs {
                        out.push(json!(["EVENT", sub, back]));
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

/// Starts a loopback listener and serves each connection with `serve`; returns its `ws://` address.
async fn listen<F, Fut>(serve: F) -> String
where
    F: Fn(tokio::net::TcpStream) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            tokio::spawn(serve(sock));
        }
    });
    url
}

#[test]
fn a_join_is_signed_at_once_when_one_relay_hangs_and_one_refuses() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    rt.block_on(async {
        let (signer, user) = (Arc::new(Keys::generate()), Arc::new(Keys::generate()));
        let good = {
            let (signer, user) = (signer.clone(), user.clone());
            listen(move |sock| serve_signer(sock, signer.clone(), user.clone())).await
        };
        // Accepts the connection, then says nothing, ever.
        let hangs = listen(|sock| async move {
            tokio::time::sleep(Duration::from_secs(300)).await;
            drop(sock);
        })
        .await;
        // Refuses the WebSocket upgrade, as relay.damus.io did on the device check.
        let refuses = listen(|mut sock| async move {
            let _ = sock.write_all(b"HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n").await;
            let _ = sock.shutdown().await;
        })
        .await;
        let app = Keys::generate();
        let persisted = PersistedSession {
            app_secret_key: app.secret_key().to_secret_hex(),
            bunker_uri: format!("bunker://{}?relay={hangs}&relay={refuses}&relay={good}", signer.public_key().to_hex()),
            scope: Some(super::native_signer::play_scope()),
        };
        let session = BunkerSession::restore(persisted, SessionOptions::default(), super::native_signer::play_scope()).unwrap();
        let started = Instant::now();
        let signed = tokio::time::timeout(
            Duration::from_secs(8),
            super::native_signer::build_join_auth_event(&session, &"ab".repeat(32), "axenstax-join:lan"),
        )
        .await
        .expect("the join is signed without waiting on the relays that are down")
        .expect("signed");
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
        assert_eq!(signed.pubkey, user.public_key().to_bytes(), "signed by the user's key, through the signer");
        assert_eq!(signed.kind, super::AUTH_EVENT_KIND as u32, "the same kind as ever");
    });
}
