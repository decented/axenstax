//! WebSocket transport (native) — the dedicated-server pipe the native client speaks.
//!
//! Plain `ws` only: TLS is terminated by the Caddy front in the Docker image, so the engine never
//! needs a TLS stack here. This module is the server accept loop plus a native client connector.
//! The web build has no network join (Tier 3 S10a, decision 11), so there is no browser half.
//!
//! It mirrors `network.rs` (QUIC): an accept thread runs a tokio runtime,
//! accepts connections, and hands each to `HostedServer` as an opaque
//! `Box<dyn ServerTransport>` over the same mpsc channel the QUIC accept thread
//! uses. The hosted server never learns which transport a client arrived on.
//!
//! WebSocket is reliable + ordered; the server accepts messages up to
//! `protocol::MAX_WIRE_PACKET_LEN`, the same cap as the QUIC stream framing.

#![cfg(not(target_arch = "wasm32"))]

use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

use crate::transport::{ClientTransport, Packet, ServerTransport};

/// Default plain-WebSocket port the dedicated server listens on. Caddy
/// reverse-proxies `wss://host/ws` here; native clients may also connect
/// directly as `ws://host:6767`. (6767 = the "6-7" meme number — memorable,
/// in the registered/unprivileged range, and clash-free with common services.)
pub const DEFAULT_WS_PORT: u16 = 6767;

// ───────────────────────── server side (one client) ─────────────────────────

/// Server-side handle to one WebSocket-connected client. The reader/writer
/// tasks live on the accept thread's runtime; this struct holds only the
/// channel ends the (synchronous) game loop polls.
pub struct WebSocketServerTransport {
    outbound: tokio::sync::mpsc::UnboundedSender<Charged>,
    inbound: mpsc::Receiver<Packet>,
    /// Set by the reader task once the socket is gone.
    closed: Arc<AtomicBool>,
    /// Tier 3 S6b-1 — bytes queued for the writer and not yet taken by it (as QUIC's `queued`): added at
    /// enqueue, taken off when the writer dequeues the frame. Paces Plan bodies only; closes nothing.
    queued: Arc<AtomicUsize>,
}

/// Tier 3 S6b-1 fix round (B4-B9 review) — a frame on its way to the writer, holding its charge on the queue
/// count: the charge comes off when the frame is dropped, wherever that is (taken by the writer, refused by a
/// closed queue, or still in the queue when the writer's end goes), so no race between a send and the writer
/// failing can leave a charge for a frame nobody will write.
struct Charged {
    data: Vec<u8>,
    charge: usize,
    queued: Arc<AtomicUsize>,
}

impl Charged {
    fn new(data: Vec<u8>, queued: &Arc<AtomicUsize>) -> Charged {
        queued.fetch_add(data.len(), Ordering::Relaxed);
        Charged { charge: data.len(), data, queued: queued.clone() }
    }

    /// The bytes, the charge given back as the writer takes them.
    fn take(mut self) -> Vec<u8> {
        std::mem::take(&mut self.data)
    }
}

impl Drop for Charged {
    fn drop(&mut self) {
        self.queued.fetch_sub(self.charge, Ordering::Relaxed);
    }
}

impl ServerTransport for WebSocketServerTransport {
    fn send_to_client(&self, data: &[u8]) {
        // A refused send hands the frame back, and dropping it gives its charge back.
        let _ = self.outbound.send(Charged::new(data.to_vec(), &self.queued));
    }
    fn queued_bytes(&self) -> Option<usize> {
        Some(self.queued.load(Ordering::Relaxed))
    }
    fn try_recv_from_client(&self) -> Option<Packet> {
        self.inbound.try_recv().ok()
    }
    fn is_websocket(&self) -> bool {
        true
    }
    fn is_closed(&self) -> bool {
        // Acquire pairs with the reader's Release: closed ⇒ its last frame is in `inbound` (FU4a, L3).
        self.closed.load(Ordering::Acquire)
    }
}

/// How long one accepted TCP connection gets to finish its WebSocket upgrade.
/// Each upgrade runs in its own task, so a peer that connects and says nothing
/// only ever holds up itself (audit 2026-09-27: one idle socket used to block
/// every later join for good).
pub const WS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);

// ─────────────────────── client side (native joiner) ────────────────────────

/// Client-side handle to a remote WebSocket server (native joiner).
pub struct WebSocketClientTransport {
    outbound: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
    inbound: mpsc::Receiver<Packet>,
    /// The normalised `host[:port]` this socket dialled (v66 join origin).
    ws_host: String,
    _thread: Option<thread::JoinHandle<()>>,
}

impl ClientTransport for WebSocketClientTransport {
    fn send_to_server(&self, data: &[u8]) {
        let _ = self.outbound.send(data.to_vec());
    }
    fn try_recv_from_server(&self) -> Option<Packet> {
        self.inbound.try_recv().ok()
    }
    fn ws_host(&self) -> Option<String> {
        Some(self.ws_host.clone())
    }
    /// The bridge thread returns when the socket closes or errors.
    fn is_closed(&self) -> bool {
        self._thread.as_ref().is_some_and(|h| h.is_finished())
    }
}

// ─────────────────────────────── bridges ────────────────────────────────────

/// The server-side writer: each queued frame onto `sink`, its charge taken off `queued` as it is taken from the
/// queue. `Some(sink)` once the game side let go (the caller closes it); `None` when the socket failed.
async fn write_out<S>(mut sink: S, mut out_rx: tokio::sync::mpsc::UnboundedReceiver<Charged>) -> Option<S>
where
    S: futures_util::Sink<Message> + Unpin,
{
    while let Some(frame) = out_rx.recv().await {
        let data = frame.take();
        // tungstenite 0.26: `Binary` holds `Bytes`; `Vec<u8>` converts losslessly.
        if sink.send(Message::Binary(data.into())).await.is_err() {
            // The socket is gone (Codex review of B1 to B3, fix 4): nothing queued will be written. Closing and
            // dropping the queue drops every frame in it, each giving its charge back; a send that lands after
            // the close is refused and its frame dropped the same way (fix round, B4-B9 review).
            out_rx.close();
            while out_rx.try_recv().is_ok() {}
            return None;
        }
    }
    Some(sink)
}

/// Bridge an accepted server-side WebSocket into a `ServerTransport`. Spawns a
/// reader task (socket → inbound mpsc) and a writer task (outbound mpsc →
/// socket) on the CURRENT tokio runtime. On close/error the reader injects a
/// synthetic `Disconnect` packet so `HostedServer` releases the slot.
fn bridge_ws_server<S>(ws: tokio_tungstenite::WebSocketStream<S>) -> WebSocketServerTransport
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel::<Charged>();
    let (in_tx, in_rx) = mpsc::channel::<Packet>();
    let (sink, mut stream) = ws.split();
    let closed = Arc::new(AtomicBool::new(false));
    let closed_reader = closed.clone();
    let queued = Arc::new(AtomicUsize::new(0));

    // Writer: drain the outbound queue onto the socket. When the game side
    // drops the transport (slot freed), flush and send a Close frame.
    tokio::spawn(async move {
        if let Some(mut sink) = write_out(sink, out_rx).await {
            let _ = sink.close().await;
        }
    });

    // Reader: socket → inbound queue; synthesize a Disconnect on close.
    tokio::spawn(async move {
        while let Some(item) = stream.next().await {
            match item {
                // `.to_vec()` works for Vec<u8> and Bytes payloads alike.
                Ok(Message::Binary(b)) => {
                    if in_tx.send(b.to_vec()).is_err() {
                        break;
                    }
                }
                Ok(Message::Close(_)) | Err(_) => break,
                _ => {} // text/ping/pong — ignored (constant 20 TPS traffic keeps it warm)
            }
        }
        // Release after the last frame's send: whoever sees `closed` sees that frame (FU4a, L3).
        closed_reader.store(true, Ordering::Release);
        let dc =
            crate::protocol::serialize_packet(crate::protocol::PacketType::Disconnect, &());
        let _ = in_tx.send(dc);
    });

    WebSocketServerTransport { outbound: out_tx, inbound: in_rx, closed, queued }
}

/// The accept-side WebSocket limits: one message (and one frame) is at most
/// [`crate::protocol::MAX_WIRE_PACKET_LEN`] — the same cap the QUIC framing
/// uses (gap-audit T2-12). tungstenite's defaults (64 MiB messages, 16 MiB
/// frames) would buffer a message the engine can never decode; past this cap
/// tungstenite refuses it on the frame header and the reader drops the
/// connection.
fn server_ws_config() -> tokio_tungstenite::tungstenite::protocol::WebSocketConfig {
    tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(crate::protocol::MAX_WIRE_PACKET_LEN))
        .max_frame_size(Some(crate::protocol::MAX_WIRE_PACKET_LEN))
}

/// Spawn the WebSocket accept thread. Mirrors
/// `hosted_server::spawn_quic_accept_thread`: a tokio runtime accepts
/// connections up to `max_remote_players` and pushes each as a
/// `Box<dyn ServerTransport>` to the hosted server.
pub fn spawn_ws_accept_thread(
    port: u16,
    max_remote_players: usize,
    current_remote: Arc<AtomicUsize>,
    shutdown: Arc<AtomicBool>,
    remote_tx: mpsc::Sender<Box<dyn ServerTransport>>,
) -> Result<thread::JoinHandle<()>, String> {
    thread::Builder::new()
        .name("ws-accept".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("tokio runtime for ws accept loop");

            rt.block_on(async move {
                let bind_addr: SocketAddr =
                    format!("0.0.0.0:{port}").parse().expect("valid bind address");
                let listener = match TcpListener::bind(bind_addr).await {
                    Ok(l) => {
                        log::info!("WebSocket server listening on {bind_addr}");
                        l
                    }
                    Err(e) => {
                        log::error!("Failed to bind WebSocket port {port}: {e}");
                        return;
                    }
                };

                while !shutdown.load(Ordering::Relaxed) {
                    match tokio::time::timeout(Duration::from_secs(1), listener.accept()).await {
                        Ok(Ok((stream, peer))) => {
                            // Admission seam (Spec A §6) — today HardCap; Queue /
                            // OneInOneOut / BitcoinGated plug in here later. Routed
                            // through the seam so the cap isn't a buried `if`.
                            if let crate::admission::Admission::Reject(reason) =
                                crate::admission::decide(
                                    crate::admission::AdmissionPolicy::HardCap,
                                    current_remote.load(Ordering::Relaxed),
                                    max_remote_players,
                                )
                            {
                                log::info!("Rejecting WS connection from {peer} — {reason}");
                                continue;
                            }
                            // Reserve the seat now so a burst of concurrent
                            // upgrades can't overshoot the cap; handed back if
                            // the upgrade fails or times out.
                            current_remote.fetch_add(1, Ordering::Relaxed);
                            let remote_tx = remote_tx.clone();
                            let current_remote = current_remote.clone();
                            tokio::spawn(async move {
                                let upgraded = tokio::time::timeout(
                                    WS_HANDSHAKE_TIMEOUT,
                                    tokio_tungstenite::accept_async_with_config(
                                        stream,
                                        Some(server_ws_config()),
                                    ),
                                )
                                .await;
                                let handed_over = match upgraded {
                                    Ok(Ok(ws)) => {
                                        log::info!("WebSocket player connected from {peer}");
                                        let transport = bridge_ws_server(ws);
                                        remote_tx.send(Box::new(transport)).is_ok()
                                    }
                                    Ok(Err(e)) => {
                                        log::warn!("WS handshake failed from {peer}: {e}");
                                        false
                                    }
                                    Err(_) => {
                                        log::warn!("WS handshake from {peer} timed out");
                                        false
                                    }
                                };
                                if !handed_over {
                                    crate::admission::release_seat(&current_remote);
                                }
                            });
                        }
                        Ok(Err(e)) => log::warn!("WS accept error: {e}"),
                        Err(_) => {} // timeout → re-check shutdown flag
                    }
                }
                log::info!("WebSocket accept loop stopped");
            });
        })
        .map_err(|e| format!("Failed to spawn WebSocket accept thread: {e}"))
}

/// Connect (native) to a `ws://` server. Returns immediately; the connection is
/// established on a background thread (mirrors `network::connect_to_server`).
/// Bytes queued via `send_to_server` before the socket opens are flushed once
/// connected. Native joiners use `ws://host:6767`; the browser uses the
/// Caddy-fronted `wss://host:8443/ws`.
///
/// `url` must be the address actually dialled (after any `axenstax://` /
/// relay resolution): its normalised host becomes the join origin the player
/// signs (v66), so a URL whose host can't be normalised is refused here.
pub fn connect_ws(url: &str) -> Result<WebSocketClientTransport, String> {
    let ws_host = crate::signet::ws_host::ws_url_host(url)
        .map_err(|e| format!("Can't join '{url}': {e}"))?;
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let (in_tx, in_rx) = mpsc::channel::<Packet>();
    let url = url.to_string();

    let handle = thread::Builder::new()
        .name("ws-client".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime for ws client");

            rt.block_on(async move {
                let (ws, _resp) = match tokio_tungstenite::connect_async(&url).await {
                    Ok(x) => x,
                    Err(e) => {
                        log::error!("WebSocket connect to {url} failed: {e}");
                        return;
                    }
                };
                log::info!("Connected to server at {url}");
                let (mut sink, mut stream) = ws.split();
                loop {
                    tokio::select! {
                        item = stream.next() => match item {
                            Some(Ok(Message::Binary(b))) => { let _ = in_tx.send(b.to_vec()); }
                            Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                            _ => {}
                        },
                        out = out_rx.recv() => match out {
                            Some(data) => {
                                if sink.send(Message::Binary(data.into())).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                }
                log::info!("WebSocket client bridge closed");
            });
        })
        .map_err(|e| format!("Failed to spawn ws client thread: {e}"))?;

    Ok(WebSocketClientTransport { outbound: out_tx, inbound: in_rx, ws_host, _thread: Some(handle) })
}

#[cfg(test)]
mod tests {
    use crate::hosted_server::{HostedServer, RemoteTransport};

    /// Codex review of B1 to B3, fix 4: a socket that fails gives back the charge of the frame it failed on
    /// and of every frame still queued behind it, and a frame queued after it is refused (its charge given
    /// back by `send_to_client`), so the count is the bytes that can still be written: none.
    #[test]
    fn a_writer_that_fails_gives_back_the_charge_of_every_frame_it_drops() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<super::Charged>();
        let queued = Arc::new(AtomicUsize::new(0));
        for n in [10, 200, 3_000] {
            assert!(tx.send(super::Charged::new(vec![0; n], &queued)).is_ok());
        }
        assert_eq!(queued.load(Ordering::Relaxed), 3_210);
        let gone = futures_util::sink::unfold((), |(), _m: super::Message| async { Err::<(), &str>("the socket is gone") });
        let out = rt.block_on(super::write_out(Box::pin(gone), rx));
        assert!(out.is_none(), "the writer ended on the failure");
        assert_eq!(queued.load(Ordering::Relaxed), 0, "no charge is left for a frame that will never be written");
        assert!(tx.send(super::Charged::new(vec![1], &queued)).is_err(), "nothing more is taken");
        assert_eq!(queued.load(Ordering::Relaxed), 0, "and the refused frame's charge came back");
    }
    use crate::remote_client::{ConnectionState, RemoteClient};
    use std::time::Duration;

    /// Gap-audit T2-12: the WebSocket accept side refuses a message (or
    /// frame) bigger than the engine could ever decode — the same cap as the
    /// QUIC framing — instead of tungstenite's 64 MiB default.
    #[test]
    fn the_websocket_accept_cap_is_the_packet_decode_cap() {
        let cfg = super::server_ws_config();
        assert_eq!(cfg.max_message_size, Some(crate::protocol::MAX_WIRE_PACKET_LEN));
        assert_eq!(cfg.max_frame_size, Some(crate::protocol::MAX_WIRE_PACKET_LEN));
    }

    /// End-to-end native WebSocket join: a dedicated server (0 local players)
    /// accepts a WebSocket client, completes the handshake, and hands back the
    /// world's REAL seed (gap G3 — was a hardcoded 42). Drives the full path:
    /// accept thread → `bridge_ws_server` → `HostedServer` → `JoinAccept` →
    /// `RemoteClient::poll`. Uses real localhost sockets, so it pumps with a
    /// generous timeout rather than asserting on a single tick.
    #[test]
    fn websocket_client_joins_and_receives_real_seed() {
        let _guard = crate::save::WorldsRootGuard::new("ws-join");
        let port = 47137; // fixed, unusual; only one such test runs.
        let seed: u32 = 0x00AB_CDEF;

        let mut hs = HostedServer::start(
            0,
            "ws-join-world".into(),
            seed,
            2,
            RemoteTransport::WebSocket { port },
        )
        .expect("start dedicated WebSocket server");
        hs.set_ws_public_hosts(crate::signet::ws_host::PublicHosts::parse(&["127.0.0.1"], port).unwrap());

        // Let the accept thread bind the listener before connecting.
        std::thread::sleep(Duration::from_millis(400));

        let mut client =
            RemoteClient::connect_websocket(&format!("ws://127.0.0.1:{port}"), "Tester", None)
                .expect("connect WebSocket client");

        // Pump server + client until joined (or time out at ~6s).
        let mut joined_seed: Option<u32> = None;
        for _ in 0..300 {
            hs.tick();
            client.poll();
            if let ConnectionState::Connected { seed: s, .. } = &client.state {
                joined_seed = Some(*s);
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }

        hs.shutdown();
        assert_eq!(
            joined_seed,
            Some(seed),
            "WebSocket client must reach Connected with the server's REAL seed (G3)"
        );
    }

    /// Tier 3 S6b-1 (B2, W rig) — a server-side WebSocket transport on loopback and the address it serves.
    fn accepted(rt: &tokio::runtime::Runtime, listener: tokio::net::TcpListener) -> super::WebSocketServerTransport {
        rt.block_on(async move {
            let (stream, _) = listener.accept().await.expect("a connection");
            let ws = tokio_tungstenite::accept_async_with_config(stream, Some(super::server_ws_config())).await.expect("the upgrade");
            super::bridge_ws_server(ws)
        })
    }

    fn rt() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
    }

    fn wait_until(mut f: impl FnMut() -> bool) -> bool {
        for _ in 0..500 {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    /// Tier 3 S6b-1 (B2) — the WebSocket transport counts what it holds queued, as QUIC does: the count rises at
    /// enqueue and falls as the writer takes each frame, back to nothing once a reading client has had them all.
    #[test]
    fn the_websocket_queue_count_falls_as_frames_leave() {
        use crate::transport::{ClientTransport, ServerTransport};
        let rt = rt();
        let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let addr = listener.local_addr().unwrap();
        let client = super::connect_ws(&format!("ws://{addr}")).expect("a client");
        let server = accepted(&rt, listener);
        assert_eq!(server.queued_bytes(), Some(0), "nothing queued yet");
        let frame = vec![7u8; 10_000];
        for _ in 0..200 {
            server.send_to_client(&frame);
        }
        let mut got = 0;
        assert!(
            wait_until(|| {
                while client.try_recv_from_server().is_some() {
                    got += 1;
                }
                got == 200
            }),
            "the client had them all ({got})"
        );
        assert!(wait_until(|| server.queued_bytes() == Some(0)), "the count is back to nothing: {:?}", server.queued_bytes());
        drop(server);
        drop(rt);
    }

    /// Tier 3 S6b-1 (B2, round 2 fix 1) — a client that stops reading builds up a count the Plan body's pacing
    /// reads, and the transport does NOT disconnect it on that count (no all-traffic bound on WebSocket).
    #[test]
    fn a_websocket_client_that_stops_reading_builds_a_count_and_is_not_disconnected() {
        use crate::transport::ServerTransport;
        let rt = rt();
        let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let addr = listener.local_addr().unwrap();
        let connect = rt.spawn(async move {
            let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
            tokio_tungstenite::client_async(format!("ws://{addr}"), tcp).await.unwrap().0
        });
        let server = accepted(&rt, listener);
        // Held, never read.
        let _silent = rt.block_on(connect).unwrap();
        let frame = vec![9u8; 10_000];
        let total = 4 * crate::network::MAX_OUTBOUND_QUEUE_BYTES;
        for _ in 0..total / frame.len() {
            server.send_to_client(&frame);
        }
        std::thread::sleep(Duration::from_millis(500));
        let queued = server.queued_bytes().expect("a WebSocket counts");
        assert!(queued > crate::network::MAX_OUTBOUND_QUEUE_BYTES, "most of it waits: {queued}");
        assert!(queued <= total, "never more than was sent: {queued}");
        assert!(!server.is_closed(), "the count closes nothing");
        drop(server);
        drop(rt);
    }

    /// Fix round (B4-B9 review) — a frame the writer never takes gives its charge back whenever it is dropped:
    /// frames left in the queue when the writer's end goes (the race where a send lands after the writer's last
    /// look), and a send after that. The count never keeps a frame nobody will write.
    #[test]
    fn frames_the_writer_never_takes_give_their_charge_back() {
        use crate::transport::ServerTransport;
        use std::sync::atomic::{AtomicBool, AtomicUsize};
        use std::sync::Arc;
        let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
        let (_in_tx, in_rx) = std::sync::mpsc::channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let t = super::WebSocketServerTransport { outbound: out_tx, inbound: in_rx, closed: Arc::new(AtomicBool::new(false)), queued };
        for _ in 0..3 {
            t.send_to_client(&[1; 100]);
        }
        assert_eq!(t.queued_bytes(), Some(300));
        drop(out_rx);
        assert_eq!(t.queued_bytes(), Some(0), "the frames left in the dropped queue gave their charge back");
        t.send_to_client(&[1; 50]);
        assert_eq!(t.queued_bytes(), Some(0), "a send after the writer went is charged nothing");
    }

    /// Audit 2026-09-27: `accept_async` ran inline in the single accept loop
    /// with no timeout, so one TCP connection that never sent its upgrade
    /// blocked every later join until restart. With the idle socket still
    /// open, a real client must join.
    #[test]
    fn an_idle_tcp_connection_does_not_block_a_real_join() {
        let _guard = crate::save::WorldsRootGuard::new("ws-idle");
        let port = 47139; // fixed, unusual; distinct from the test above.

        let mut hs = HostedServer::start(
            0,
            "ws-idle-world".into(),
            7,
            2,
            RemoteTransport::WebSocket { port },
        )
        .expect("start dedicated WebSocket server");
        hs.set_ws_public_hosts(crate::signet::ws_host::PublicHosts::parse(&["127.0.0.1"], port).unwrap());
        std::thread::sleep(Duration::from_millis(400));

        // Connect and say nothing — held open for the whole test.
        let _idle = std::net::TcpStream::connect(("127.0.0.1", port)).expect("idle tcp");
        std::thread::sleep(Duration::from_millis(200));

        let mut client =
            RemoteClient::connect_websocket(&format!("ws://127.0.0.1:{port}"), "Tester", None)
                .expect("connect WebSocket client");
        let mut joined = false;
        for _ in 0..200 {
            hs.tick();
            client.poll();
            if matches!(client.state, ConnectionState::Connected { .. }) {
                joined = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        hs.shutdown();
        assert!(joined, "a real client must join while an idle socket is open");
    }
}
