//! Test-only misbehaving relays on `127.0.0.1`, for the bounds on the engine's
//! relay sockets (the 2026-12 security review): a TCP listener that accepts and
//! never speaks (it never completes a WebSocket handshake), and a scripted
//! WebSocket relay that answers each `REQ` with whatever frames the test hands
//! it and then holds the socket open without `EOSE` unless told to send one.
//! Loopback only; each lives as long as its value.
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

/// What a scripted relay sends after a `REQ`: given the subscription id and
/// the filter, the text frames to send (in order).
pub(crate) type Script = dyn Fn(&str, &Value) -> Vec<String> + Send + Sync;

pub(crate) struct MockRelay {
    url: String,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl MockRelay {
    pub(crate) fn url(&self) -> String {
        self.url.clone()
    }

    /// Accepts TCP and never writes a byte: a WebSocket (or TLS) handshake
    /// against it never completes.
    pub(crate) fn silent() -> Self {
        Self::spawn(|sock| async move {
            let _keep = sock;
            std::future::pending::<()>().await;
        })
    }

    /// A WebSocket relay that answers every `REQ` with `script`'s frames,
    /// sent after `delay`, then keeps the socket open (reading and ignoring
    /// whatever else arrives).
    pub(crate) fn scripted(delay: Duration, script: impl Fn(&str, &Value) -> Vec<String> + Send + Sync + 'static) -> Self {
        let script: Arc<Script> = Arc::new(script);
        Self::spawn(move |sock| {
            let script = script.clone();
            async move {
                let Ok(mut ws) = tokio_tungstenite::accept_async(sock).await else { return };
                while let Some(Ok(msg)) = ws.next().await {
                    let Message::Text(t) = msg else { continue };
                    let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&t) else { continue };
                    if a.first().and_then(Value::as_str) != Some("REQ") {
                        continue;
                    }
                    let sub = a.get(1).and_then(Value::as_str).unwrap_or_default().to_string();
                    let filter = a.get(2).cloned().unwrap_or(Value::Null);
                    tokio::time::sleep(delay).await;
                    for f in script(&sub, &filter) {
                        if ws.send(Message::Text(f.into())).await.is_err() {
                            return;
                        }
                    }
                }
            }
        })
    }

    /// A WebSocket relay that completes the handshake and then never reads
    /// another byte: once the socket's buffers fill, a client's sends to it
    /// stop completing.
    pub(crate) fn never_reads() -> Self {
        Self::spawn_with(Some(4096), |sock| async move {
            let Ok(ws) = tokio_tungstenite::accept_async(sock).await else { return };
            let _keep = ws;
            std::future::pending::<()>().await;
        })
    }

    fn spawn<F, Fut>(serve: F) -> Self
    where
        F: Fn(tokio::net::TcpStream) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        Self::spawn_with(None, serve)
    }

    /// `rcvbuf`: the accepted sockets' receive buffer, so a relay that never
    /// reads fills up after a few KiB rather than megabytes.
    fn spawn_with<F, Fut>(rcvbuf: Option<u32>, serve: F) -> Self
    where
        F: Fn(tokio::net::TcpStream) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let stop = Arc::new(AtomicBool::new(false));
        let sp = stop.clone();
        let (port_tx, port_rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("test-mock-relay".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
                rt.block_on(async move {
                    let socket = tokio::net::TcpSocket::new_v4().unwrap();
                    if let Some(n) = rcvbuf {
                        socket.set_recv_buffer_size(n).unwrap();
                    }
                    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
                    let listener = socket.listen(16).unwrap();
                    port_tx.send(listener.local_addr().unwrap().port()).unwrap();
                    while !sp.load(Ordering::Relaxed) {
                        tokio::select! {
                            r = listener.accept() => if let Ok((sock, _)) = r {
                                tokio::spawn(serve(sock));
                            },
                            _ = tokio::time::sleep(Duration::from_millis(20)) => {}
                        }
                    }
                });
            })
            .unwrap();
        let url = format!("ws://127.0.0.1:{}", port_rx.recv().expect("mock relay bound"));
        Self { url, stop, thread: Some(thread) }
    }
}

impl Drop for MockRelay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// `["EVENT", sub, event]` as a text frame.
pub(crate) fn event_frame(sub: &str, ev: &nostr::Event) -> String {
    use nostr::JsonUtil;
    format!("[\"EVENT\",{},{}]", Value::String(sub.to_string()), ev.as_json())
}

/// `["EOSE", sub]` as a text frame.
pub(crate) fn eose_frame(sub: &str) -> String {
    serde_json::json!(["EOSE", sub]).to_string()
}
