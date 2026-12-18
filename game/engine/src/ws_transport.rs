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
    /// enqueue, taken off when the writer dequeues the frame. Paces Plan bodies, and (2026-12 security
    /// review, A1) a send that would take it past [`crate::network::MAX_OUTBOUND_QUEUE_BYTES`] closes the
    /// connection, as QUIC does.
    queued: Arc<AtomicUsize>,
    /// Set to `true` to make the writer and reader tasks drop the socket now (the queue went past the
    /// bound). The writer drops its queue (every frame gives its charge back) without waiting on a socket
    /// that is not being read.
    kill: tokio::sync::watch::Sender<bool>,
    /// 2026-12 security review (A3): this connection's place in the accept loop's pool of connections still
    /// joining; given back when the join completes or the transport is dropped.
    pre_auth: Option<crate::admission::pre_auth::PreAuthTicket>,
    /// A7 — what the reader has handed over and the game thread has not read yet.
    bridge_in: crate::transport::BridgeInbound,
}

impl WebSocketServerTransport {
    fn with_pre_auth(mut self, ticket: crate::admission::pre_auth::PreAuthTicket) -> WebSocketServerTransport {
        self.pre_auth = Some(ticket);
        self
    }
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
        if self.closed.load(Ordering::Relaxed) {
            return;
        }
        // 2026-12 security review (A1): a client that stops reading used to grow this queue without bound.
        // Only the game thread adds to the count, so the check and the charge below cannot race past it.
        let queued = self.queued.load(Ordering::Relaxed);
        if queued + data.len() > crate::network::MAX_OUTBOUND_QUEUE_BYTES {
            log::warn!("WebSocket: {queued} bytes queued for a client that isn't reading; disconnecting it");
            // Release: the hosted server reaps a closed slot (it reads with Acquire).
            self.closed.store(true, Ordering::Release);
            self.kill.send_replace(true);
            return;
        }
        // A refused send hands the frame back, and dropping it gives its charge back.
        let _ = self.outbound.send(Charged::new(data.to_vec(), &self.queued));
    }
    fn queued_bytes(&self) -> Option<usize> {
        Some(self.queued.load(Ordering::Relaxed))
    }
    fn try_recv_from_client(&self) -> Option<Packet> {
        let packet = self.inbound.try_recv().ok()?;
        self.bridge_in.taken(&packet);
        Some(packet)
    }
    fn is_websocket(&self) -> bool {
        true
    }
    fn end_pre_auth(&self) {
        if let Some(ticket) = &self.pre_auth {
            ticket.end();
        }
    }
    fn holds_pre_auth(&self) -> bool {
        self.pre_auth.is_some()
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
/// How long the native client's dial has, from the start: DNS, TCP connect, TLS and the WebSocket upgrade
/// together (2026-12 security review C7). Longer than [`WS_HANDSHAKE_TIMEOUT`], whose clock starts only once
/// the server has the TCP connection, so a slow mobile or TLS link is not cut off.
pub const WS_CLIENT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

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

/// How long the writer keeps trying to flush once the game side has let go of a connection: a client that
/// is not reading cannot hold the socket (and its task) open for longer than this.
const FLUSH_GRACE: Duration = Duration::from_secs(10);

/// Resolves when `kill` is set, or [`FLUSH_GRACE`] after the transport (the sender) was dropped.
async fn killed(kill: &mut tokio::sync::watch::Receiver<bool>) {
    if kill.wait_for(|k| *k).await.is_err() {
        tokio::time::sleep(FLUSH_GRACE).await;
    }
}

/// Fix round 3 (R3-M1): how a server-side WebSocket notices a client that is gone without closing (a laptop lid
/// shut, Wi-Fi dropped: no FIN, so TCP alone takes about 15 minutes), as a QUIC connection does with its
/// keep-alive and idle timeout (`network::Liveness::DEFAULT`, the same times): the server pings every
/// `ping_every`, and a connection from which nothing (an input, an acknowledgement, a pong) has come for `idle`
/// is closed. A joined client sends an input every tick, whatever its download is doing (the two directions of a
/// TCP connection do not wait on each other), and its socket task answers every ping it reads. How fast frames
/// are written is no sign of life: on a dead socket the kernel takes them into its send buffer, which on a link
/// that was streaming chunks can hold minutes of game traffic.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WsLiveness {
    pub ping_every: Duration,
    pub idle: Duration,
}

impl WsLiveness {
    pub(crate) const DEFAULT: WsLiveness = WsLiveness {
        ping_every: match crate::network::Liveness::DEFAULT.keep_alive {
            Some(every) => every,
            None => Duration::from_secs(5),
        },
        idle: crate::network::Liveness::DEFAULT.idle,
    };
}

/// The writer's side of [`WsLiveness`]: when to ping.
struct WriterBeat {
    ping_every: Duration,
    start: tokio::time::Instant,
}

/// Resolves at the next ping time, never without a beat.
async fn ping_due(ping: &mut Option<tokio::time::Interval>) {
    match ping {
        Some(every) => {
            every.tick().await;
        }
        None => std::future::pending::<()>().await,
    }
}

/// What the writer sends next.
enum Out {
    Frame(Charged),
    Ping,
}

/// The server-side writer: each queued frame onto `sink`, its charge taken off `queued` as it is taken from the
/// queue, and a ping every [`WsLiveness::ping_every`] (R3-M1). `Some(sink)` once the game side let go (the caller
/// closes it); `None` when the socket failed or the connection was killed (the queue went past its bound).
async fn write_out<S>(
    mut sink: S,
    mut out_rx: tokio::sync::mpsc::UnboundedReceiver<Charged>,
    mut kill: tokio::sync::watch::Receiver<bool>,
    beat: Option<WriterBeat>,
) -> Option<S>
where
    S: futures_util::Sink<Message> + Unpin,
{
    let mut ping = beat.as_ref().map(|b| {
        let mut every = tokio::time::interval_at(b.start + b.ping_every, b.ping_every);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        every
    });
    loop {
        // The ping before the queue, so a backlog cannot keep it from being sent.
        let next = tokio::select! {
            biased;
            _ = killed(&mut kill) => None,
            _ = ping_due(&mut ping) => Some(Out::Ping),
            f = out_rx.recv() => match f {
                Some(f) => Some(Out::Frame(f)),
                None => return Some(sink),
            },
        };
        let message = match next {
            // tungstenite 0.26: `Binary` holds `Bytes`; `Vec<u8>` converts losslessly.
            Some(Out::Frame(frame)) => Some(Message::Binary(frame.take().into())),
            Some(Out::Ping) => Some(Message::Ping(Default::default())),
            None => None,
        };
        let sent = match message {
            Some(message) => {
                tokio::select! {
                    biased;
                    _ = killed(&mut kill) => false,
                    r = sink.send(message) => r.is_ok(),
                }
            }
            None => false,
        };

        if !sent {
            // The socket is gone or was killed (review of B1 to B3, fix 4): nothing queued will be
            // written. Closing and dropping the queue drops every frame in it, each giving its charge back; a
            // send that lands after the close is refused and its frame dropped the same way (fix round, B4-B9
            // review).
            out_rx.close();
            while out_rx.try_recv().is_ok() {}
            return None;
        }
    }
}

/// Bridge an accepted server-side WebSocket into a `ServerTransport`. Spawns a
/// reader task (socket → inbound mpsc) and a writer task (outbound mpsc →
/// socket) on the CURRENT tokio runtime. On close/error the reader injects a
/// synthetic `Disconnect` packet so `HostedServer` releases the slot.
fn bridge_ws_server<S>(ws: tokio_tungstenite::WebSocketStream<S>) -> WebSocketServerTransport
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    bridge_ws_server_with(ws, WsLiveness::DEFAULT)
}

/// [`bridge_ws_server`] with the given liveness times (tests shorten them).
fn bridge_ws_server_with<S>(ws: tokio_tungstenite::WebSocketStream<S>, liveness: WsLiveness) -> WebSocketServerTransport
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
{
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel::<Charged>();
    let (in_tx, in_rx) = mpsc::channel::<Packet>();
    let (sink, mut stream) = ws.split();
    let closed = Arc::new(AtomicBool::new(false));
    let closed_reader = closed.clone();
    let queued = Arc::new(AtomicUsize::new(0));
    let (kill, kill_writer) = tokio::sync::watch::channel(false);
    let mut kill_reader = kill.subscribe();
    let bridge_in = crate::transport::BridgeInbound::default();
    let bridge_in_reader = bridge_in.clone();
    let beat = WriterBeat { ping_every: liveness.ping_every, start: tokio::time::Instant::now() };

    // Writer: drain the outbound queue onto the socket. When the game side
    // drops the transport (slot freed), flush and send a Close frame.
    tokio::spawn(async move {
        if let Some(mut sink) = write_out(sink, out_rx, kill_writer.clone(), Some(beat)).await {
            let mut kill_writer = kill_writer;
            tokio::select! {
                biased;
                _ = killed(&mut kill_writer) => {}
                _ = sink.close() => {}
            }
        }
    });

    // Reader: socket → inbound queue; synthesize a Disconnect on close, or when nothing has come in for
    // `liveness.idle` (R3-M1).
    tokio::spawn(async move {
        loop {
            let item = tokio::select! {
                biased;
                _ = killed(&mut kill_reader) => break,
                item = tokio::time::timeout(liveness.idle, stream.next()) => match item {
                    Ok(Some(item)) => item,
                    Ok(None) => break,
                    Err(_) => {
                        log::info!("WebSocket: nothing heard from a client for {:?}; closing it", liveness.idle);
                        break;
                    }
                },
            };
            match item {
                // `.to_vec()` works for Vec<u8> and Bytes payloads alike.
                Ok(Message::Binary(b)) => {
                    let packet = b.to_vec();
                    // A7 — a flood the game thread is not reading (a stall) is cut off here.
                    if !bridge_in_reader.charge(&packet) {
                        log::warn!("WebSocket: a client sent more than the server could take in; disconnecting it");
                        break;
                    }
                    if in_tx.send(packet).is_err() {
                        break;
                    }
                }
                Ok(Message::Close(_)) | Err(_) => break,
                _ => {} // text/ping/pong — nothing to hand on; hearing it is what keeps the connection (R3-M1)
            }
        }
        // Release after the last frame's send: whoever sees `closed` sees that frame (FU4a, L3).
        closed_reader.store(true, Ordering::Release);
        let dc =
            crate::protocol::serialize_packet(crate::protocol::PacketType::Disconnect, &());
        let _ = in_tx.send(dc);
    });

    WebSocketServerTransport { outbound: out_tx, inbound: in_rx, closed, queued, kill, pre_auth: None, bridge_in }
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
                let pre_auth = crate::admission::pre_auth::PreAuthPool::new();
                let telling = Arc::new(AtomicUsize::new(0));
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
                            // 2026-12 security review (A3): the seats are for players who
                            // finished their join; a connection still joining counts in the
                            // pending pool instead (its own total and per-address caps).
                            let joined = current_remote.load(Ordering::Relaxed).saturating_sub(pre_auth.pending());
                            if let crate::admission::Admission::Reject(reason) =
                                crate::admission::decide(
                                    crate::admission::AdmissionPolicy::HardCap,
                                    joined,
                                    max_remote_players,
                                )
                            {
                                log::info!("Rejecting a WebSocket connection: {reason}");
                                continue;
                            }
                            let ticket = match pre_auth.admit(peer.ip()) {
                                Ok(ticket) => ticket,
                                Err(refusal) => {
                                    log::info!("Rejecting a WebSocket connection: {refusal}");
                                    tell_refusal(stream, refusal, &telling);
                                    continue;
                                }
                            };
                            // Reserve the connection now so a burst of concurrent
                            // upgrades can't overshoot the cap; handed back if
                            // the upgrade fails or times out.
                            current_remote.fetch_add(1, Ordering::Relaxed);
                            let remote_tx = remote_tx.clone();
                            let current_remote = current_remote.clone();
                            tokio::spawn(async move {
                                let forwarded = Arc::new(std::sync::Mutex::new(None::<String>));
                                let note_forwarded = forwarded.clone();
                                #[allow(clippy::result_large_err)] // the handshake callback's signature, set by tungstenite
                                let read_headers = move |req: &tokio_tungstenite::tungstenite::handshake::server::Request,
                                                         resp: tokio_tungstenite::tungstenite::handshake::server::Response| {
                                    if let Some(v) = req.headers().get("x-forwarded-for").and_then(|v| v.to_str().ok()) {
                                        *note_forwarded.lock().unwrap_or_else(|e| e.into_inner()) = Some(v.to_string());
                                    }
                                    Ok(resp)
                                };
                                let upgraded = tokio::time::timeout(
                                    WS_HANDSHAKE_TIMEOUT,
                                    tokio_tungstenite::accept_hdr_async_with_config(
                                        stream,
                                        read_headers,
                                        Some(server_ws_config()),
                                    ),
                                )
                                .await;
                                let handed_over = match upgraded {
                                    Ok(Ok(ws)) => {
                                        // Behind the image's TLS front every client arrives from the
                                        // proxy's address: count it against the one it forwarded.
                                        let client = crate::admission::pre_auth::is_proxy_peer(peer.ip())
                                            .then(|| forwarded.lock().unwrap_or_else(|e| e.into_inner()).clone())
                                            .flatten()
                                            .and_then(|h| crate::admission::pre_auth::forwarded_client(&h));
                                        if client.is_some_and(|ip| !ticket.rekey(ip)) {
                                            let refusal = crate::admission::pre_auth::Refusal::SourceFull;
                                            log::info!("Rejecting a WebSocket connection: {refusal}");
                                            let mut ws = ws;
                                            let _ = tokio::time::timeout(REFUSAL_TELL_TIMEOUT, ws.close(Some(refusal_frame(refusal)))).await;
                                            false
                                        } else {
                                            log::info!("A WebSocket player connected");
                                            let transport = bridge_ws_server(ws).with_pre_auth(ticket);
                                            remote_tx.send(Box::new(transport)).is_ok()
                                        }
                                    }
                                    Ok(Err(e)) => {
                                        log::warn!("A WebSocket handshake failed: {e}");
                                        false
                                    }
                                    Err(_) => {
                                        log::warn!("A WebSocket handshake timed out");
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
///
/// 2026-12 security review (D12): `wss://host:8443/ws#cert=<64 hex>` pins the server's own TLS certificate
/// (the SHA-256 of its DER), for a box whose TLS front has a self-signed certificate: that certificate and
/// no other is taken, whatever names or issuer it carries. Without a pin a `wss://` address is checked
/// against the public roots as before. A pin on a `ws://` address is refused (there is no certificate).
///
/// DNS, the TCP connect, TLS and the WebSocket upgrade together get [`WS_CLIENT_CONNECT_TIMEOUT`] (the
/// 2026-12 security review, C7): a server that accepts and never answers closes the transport, so the loading
/// screen says it could not reach the host instead of waiting out its own clock. (A DNS lookup tokio has
/// handed to its blocking pool is not stopped by this; the dial gives up on it and the thread ends when it
/// returns.)
pub fn connect_ws(url: &str) -> Result<WebSocketClientTransport, String> {
    connect_ws_within(url, WS_CLIENT_CONNECT_TIMEOUT)
}

/// [`connect_ws`] with the handshake bound given (tests shorten it).
fn connect_ws_within(url: &str, handshake: Duration) -> Result<WebSocketClientTransport, String> {
    let ws_host = crate::signet::ws_host::ws_url_host(url)
        .map_err(|e| format!("Can't join '{url}': {e}"))?;
    let (dial, pin) = split_cert_pin(url)?;
    let connector = pin.map(|pin| tokio_tungstenite::Connector::Rustls(std::sync::Arc::new(pinned_tls(pin))));
    let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let (in_tx, in_rx) = mpsc::channel::<Packet>();
    let url = dial;

    let handle = thread::Builder::new()
        .name("ws-client".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("tokio runtime for ws client");

            rt.block_on(async move {
                let dial = tokio_tungstenite::connect_async_tls_with_config(&url, None, false, connector);
                let (ws, _resp) = match tokio::time::timeout(handshake, dial).await {
                    Ok(Ok(x)) => x,
                    Ok(Err(e)) => {
                        log::error!("WebSocket connect to {url} failed: {e}");
                        return;
                    }
                    Err(_) => {
                        log::error!("WebSocket connect to {url} gave up: no answer within {handshake:?}");
                        return;
                    }
                };
                log::info!("Connected to server at {url}");
                let (mut sink, mut stream) = ws.split();
                loop {
                    tokio::select! {
                        item = stream.next() => match item {
                            Some(Ok(Message::Binary(b))) => { let _ = in_tx.send(b.to_vec()); }
                            Some(Ok(Message::Close(frame))) => {
                                if let Some(reject) = close_reason_as_reject(frame.as_ref()) {
                                    let _ = in_tx.send(reject);
                                }
                                break;
                            }
                            Some(Err(_)) | None => break,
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
            // The thread ends (and `is_closed` says so) without waiting for a DNS lookup still on the
            // runtime's blocking pool (independent review of C7).
            rt.shutdown_background();
        })
        .map_err(|e| format!("Failed to spawn ws client thread: {e}"))?;

    Ok(WebSocketClientTransport { outbound: out_tx, inbound: in_rx, ws_host, _thread: Some(handle) })
}

/// The final security review, L11: a connection the pending pool turns away is told why (a WebSocket close frame
/// with the refusal's words, `admission::pre_auth::Refusal::words`), so the player sees it rather than a dropped
/// connection. At most this many are being told at once; past that one is dropped unanswered, so refusing costs the
/// server little.
const REFUSALS_TOLD_AT_ONCE: usize = 8;
/// How long the server spends telling one refused connection (its upgrade and the close).
const REFUSAL_TELL_TIMEOUT: Duration = Duration::from_secs(5);

fn refusal_frame(refusal: crate::admission::pre_auth::Refusal) -> tokio_tungstenite::tungstenite::protocol::CloseFrame {
    use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
    tokio_tungstenite::tungstenite::protocol::CloseFrame { code: CloseCode::Again, reason: refusal.words().into() }
}

/// Finish `stream`'s upgrade and close it with `refusal`'s words, off the accept loop and bounded
/// ([`REFUSALS_TOLD_AT_ONCE`], [`REFUSAL_TELL_TIMEOUT`]).
fn tell_refusal(stream: tokio::net::TcpStream, refusal: crate::admission::pre_auth::Refusal, telling: &Arc<AtomicUsize>) {
    if telling.fetch_add(1, Ordering::Relaxed) >= REFUSALS_TOLD_AT_ONCE {
        telling.fetch_sub(1, Ordering::Relaxed);
        return;
    }
    let telling = telling.clone();
    tokio::spawn(async move {
        let _ = tokio::time::timeout(REFUSAL_TELL_TIMEOUT, async {
            if let Ok(mut ws) = tokio_tungstenite::accept_async_with_config(stream, Some(server_ws_config())).await {
                let _ = ws.close(Some(refusal_frame(refusal))).await;
            }
        })
        .await;
        telling.fetch_sub(1, Ordering::Relaxed);
    });
}

/// The client half of [`refusal_frame`]: a close frame from the server that says why is handed to the game as the
/// server's refusal (a `JoinReject` with those words, one line, at most the frame's 123 bytes), so the join screen
/// shows it. A close with no words is an ordinary close.
fn close_reason_as_reject(frame: Option<&tokio_tungstenite::tungstenite::protocol::CloseFrame>) -> Option<Vec<u8>> {
    let reason: String = frame?.reason.as_str().chars().filter(|c| !c.is_control()).take(123).collect();
    let reason = reason.trim();
    if reason.is_empty() {
        return None;
    }
    let reject = crate::protocol::JoinRejectPacket { reason: reason.to_string() };
    Some(crate::protocol::serialize_packet(crate::protocol::PacketType::JoinReject, &reject))
}

/// D12 — the address to dial and the certificate pin, from `url`'s `#cert=<64 hex>` (the rest of the
/// fragment is not sent).
fn split_cert_pin(url: &str) -> Result<(String, Option<[u8; 32]>), String> {
    let Some((base, fragment)) = url.split_once('#') else { return Ok((url.to_string(), None)) };
    let Some(at) = fragment.find("cert=") else { return Ok((base.to_string(), None)) };
    let value: String = fragment[at + 5..].chars().take_while(|c| c.is_ascii_hexdigit()).collect();
    let pin: [u8; 32] = hex::decode(&value)
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| "A certificate pin is 64 hexadecimal characters (#cert=...).".to_string())?;
    if !base.trim().to_ascii_lowercase().starts_with("wss://") {
        return Err("A certificate pin needs a wss:// address.".to_string());
    }
    Ok((base.to_string(), Some(pin)))
}

/// D12 — a TLS client that takes exactly the certificate whose SHA-256 is `pin` (and still checks the
/// handshake's signatures against it).
fn pinned_tls(pin: [u8; 32]) -> rustls::ClientConfig {
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .expect("the ring provider supports the default TLS versions")
        .dangerous()
        .with_custom_certificate_verifier(std::sync::Arc::new(PinnedCert { pin, provider }))
        .with_no_client_auth()
}

#[derive(Debug)]
struct PinnedCert {
    pin: [u8; 32],
    provider: std::sync::Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for PinnedCert {
    fn verify_server_cert(
        &self,
        end_entity: &rustls::pki_types::CertificateDer<'_>,
        _intermediates: &[rustls::pki_types::CertificateDer<'_>],
        _server_name: &rustls::pki_types::ServerName<'_>,
        _ocsp_response: &[u8],
        _now: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        use sha2::Digest as _;
        let got: [u8; 32] = sha2::Sha256::digest(end_entity.as_ref()).into();
        if got == self.pin {
            Ok(rustls::client::danger::ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(rustls::CertificateError::ApplicationVerificationFailure))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &rustls::pki_types::CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    use crate::hosted_server::{HostedServer, RemoteTransport};

    /// Independent review of B1 to B3, fix 4: a socket that fails gives back the charge of the frame it failed on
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
        let (_kill, kill_rx) = tokio::sync::watch::channel(false);
        let out = rt.block_on(super::write_out(Box::pin(gone), rx, kill_rx, None));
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

    /// 2026-12 security review (A1; replaces the S6b-1 test that pinned the unbounded queue) — a client that
    /// stops reading is disconnected once its queue would pass the same 8 MiB bound QUIC uses: the count never
    /// goes past the bound, the transport reports closed, and every queued frame gives its charge back.
    #[test]
    fn a_websocket_client_that_stops_reading_is_disconnected_past_the_bound() {
        use crate::transport::ServerTransport;
        let bound = crate::network::MAX_OUTBOUND_QUEUE_BYTES;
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
        let mut most = 0;
        for _ in 0..2 * bound / frame.len() {
            server.send_to_client(&frame);
            most = most.max(server.queued_bytes().expect("a WebSocket counts"));
        }
        assert!(most <= bound, "the count never passes the bound: {most}");
        assert!(server.is_closed(), "a client that stops reading is disconnected");
        assert!(
            wait_until(|| server.queued_bytes() == Some(0)),
            "every frame the writer will never write gave its charge back: {:?}",
            server.queued_bytes()
        );
        server.send_to_client(&frame);
        assert_eq!(server.queued_bytes(), Some(0), "nothing more is queued once closed");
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
        let (kill, _) = tokio::sync::watch::channel(false);
        let t = super::WebSocketServerTransport { outbound: out_tx, inbound: in_rx, closed: Arc::new(AtomicBool::new(false)), queued, kill, pre_auth: None, bridge_in: Default::default() };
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

    /// Pump until `client` joins or fails: `Ok` when it joined, else what it was told.
    fn join_within(hs: &mut HostedServer, client: &mut RemoteClient) -> Result<(), String> {
        for _ in 0..300 {
            hs.tick();
            client.poll();
            match &client.state {
                ConnectionState::Connected { .. } => return Ok(()),
                ConnectionState::Failed(why) => return Err(why.clone()),
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        Err("still waiting".into())
    }

    /// 2026-12 security review (A3): upgraded connections that never join used to hold every seat until
    /// their minute ran out, renewable for good. They now wait in their own pool, so with both seats of a
    /// two-seat server "taken" by silent sockets a real player still joins; and the seat cap still holds,
    /// checked as each join completes.
    #[test]
    fn silent_upgraded_sockets_do_not_fill_the_server() {
        let _guard = crate::save::WorldsRootGuard::new("ws-silent");
        let port = 47141; // fixed, unusual; distinct from the tests above.
        let mut hs = HostedServer::start(0, "ws-silent-world".into(), 7, 2, RemoteTransport::WebSocket { port })
            .expect("start dedicated WebSocket server");
        hs.set_ws_public_hosts(crate::signet::ws_host::PublicHosts::parse(&["127.0.0.1"], port).unwrap());
        std::thread::sleep(Duration::from_millis(400));

        let rt = rt();
        let _silent: Vec<_> = (0..2)
            .map(|_| {
                rt.block_on(tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}")))
                    .expect("a silent socket upgrades")
                    .0
            })
            .collect();
        for _ in 0..20 {
            hs.tick();
            std::thread::sleep(Duration::from_millis(10));
        }

        let mut first = RemoteClient::connect_websocket(&format!("ws://127.0.0.1:{port}"), "First", None)
            .expect("connect WebSocket client");
        let state = join_within(&mut hs, &mut first);
        assert_eq!(state, Ok(()), "a real player joins past silent sockets");
        let mut second = RemoteClient::connect_websocket(&format!("ws://127.0.0.1:{port}"), "Second", None)
            .expect("connect WebSocket client");
        let state = join_within(&mut hs, &mut second);
        assert_eq!(state, Ok(()), "and a second fills the other seat");
        let mut third = RemoteClient::connect_websocket(&format!("ws://127.0.0.1:{port}"), "Third", None)
            .expect("connect WebSocket client");
        let state = join_within(&mut hs, &mut third);
        hs.shutdown();
        assert!(state.is_err(), "a third player finds the world full");
    }

    /// 2026-12 security review (D7): the server logs no client address. A source guard over the files that
    /// accept connections: no log statement formats a peer or remote address. (The server's own listening
    /// address, and a joiner's log of the host it dialled, are not a client's address.)
    #[test]
    fn no_server_log_line_carries_a_client_address() {
        let files = [
            ("ws_transport.rs", include_str!("ws_transport.rs")),
            ("hosted_server.rs", include_str!("hosted_server.rs")),
            ("network.rs", include_str!("network.rs")),
            ("online_host.rs", include_str!("online_host.rs")),
        ];
        let forbidden = ["{peer", "peer}", "remote_addr", "remote_address"];
        for (name, text) in files {
            let lines: Vec<&str> = text.lines().collect();
            let mut i = 0;
            while i < lines.len() {
                let line = lines[i];
                let is_log = ["log::info!", "log::warn!", "log::error!", "log::debug!", "log::trace!"]
                    .iter()
                    .any(|m| line.contains(m));
                if is_log {
                    let start = i;
                    let mut statement = String::from(line);
                    while !statement.contains(");") && i + 1 < lines.len() {
                        i += 1;
                        statement.push_str(lines[i]);
                    }
                    for token in forbidden {
                        assert!(!statement.contains(token), "{name}:{}: a log line carries a client address: {statement}", start + 1);
                    }
                }
                i += 1;
            }
        }
    }

    /// 2026-12 security review (D12): a `wss://` server with a self-signed certificate (the Docker image's TLS
    /// front on a box with no domain) is reached when the address pins that certificate, and refused with a
    /// wrong pin or none.
    #[test]
    fn a_pinned_self_signed_wss_server_is_reached_and_any_other_is_refused() {
        use crate::transport::ClientTransport;
        use sha2::Digest as _;
        let certified = rcgen::generate_simple_self_signed(vec!["localhost".to_string(), "127.0.0.1".to_string()]).unwrap();
        let cert_der = certified.cert.der().clone();
        let key_der = rustls::pki_types::PrivateKeyDer::Pkcs8(certified.key_pair.serialize_der().into());
        let pin = hex::encode(sha2::Sha256::digest(cert_der.as_ref()));
        let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
        let server_cfg = std::sync::Arc::new(
            rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert_der], key_der)
                .unwrap(),
        );
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let Ok(stream) = stream else { continue };
                let cfg = server_cfg.clone();
                std::thread::spawn(move || {
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let Ok(conn) = rustls::ServerConnection::new(cfg) else { return };
                    let tls = rustls::StreamOwned::new(conn, stream);
                    if let Ok(mut ws) = tokio_tungstenite::tungstenite::accept(tls) {
                        let _ = ws.send(tokio_tungstenite::tungstenite::Message::Binary(vec![4, 2].into()));
                        let _ = ws.flush();
                        std::thread::sleep(Duration::from_millis(500));
                    }
                });
            }
        });
        let reached = |url: String| {
            let client = super::connect_ws(&url).expect("dialled");
            let mut got = false;
            wait_until(|| {
                got |= client.try_recv_from_server().is_some();
                got || client.is_closed()
            });
            got
        };
        assert!(reached(format!("wss://127.0.0.1:{port}/ws#cert={pin}")), "the pinned certificate is taken");
        let wrong = "00".repeat(32);
        assert!(!reached(format!("wss://127.0.0.1:{port}/ws#cert={wrong}")), "another pin is refused");
        assert!(!reached(format!("wss://127.0.0.1:{port}/ws")), "no pin: a self-signed certificate is refused");
        assert!(super::connect_ws(&format!("ws://127.0.0.1:{port}/ws#cert={pin}")).is_err(), "a pin needs wss");
        assert!(super::connect_ws(&format!("wss://127.0.0.1:{port}/ws#cert=abc")).is_err(), "a short pin is refused");
    }

    /// The 2026-12 security review, C7: a server that accepts the connection and never answers the upgrade
    /// closes the client's transport once the handshake bound passes (the loading screen then says it could not
    /// reach the host), and not before.
    #[test]
    fn a_server_that_never_answers_the_upgrade_closes_the_client_in_time() {
        use crate::transport::ClientTransport;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        // Accept and hold the socket open, saying nothing.
        let held = std::thread::spawn(move || listener.accept().map(|(stream, _)| stream));
        let bound = Duration::from_millis(300);
        let started = std::time::Instant::now();
        let client = super::connect_ws_within(&format!("ws://127.0.0.1:{port}/ws"), bound).expect("dialled");
        let _socket = held.join().unwrap().expect("the connection was accepted");
        assert!(wait_until(|| client.is_closed()), "the stalled handshake never gave up");
        assert!(started.elapsed() >= bound, "gave up after {:?}, before the bound", started.elapsed());
        assert!(client.try_recv_from_server().is_none());
        assert_eq!(super::WS_CLIENT_CONNECT_TIMEOUT, Duration::from_secs(20), "the client's whole dial");
    }

    /// A server-side transport on loopback with the given liveness times, and the raw client socket.
    fn accepted_with(
        rt: &tokio::runtime::Runtime,
        liveness: super::WsLiveness,
    ) -> (super::WebSocketServerTransport, tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>) {
        let listener = rt.block_on(tokio::net::TcpListener::bind("127.0.0.1:0")).unwrap();
        let addr = listener.local_addr().unwrap();
        let connect = rt.spawn(async move {
            let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
            tokio_tungstenite::client_async(format!("ws://{addr}"), tcp).await.unwrap().0
        });
        let server = rt.block_on(async move {
            let (stream, _) = listener.accept().await.expect("a connection");
            let ws = tokio_tungstenite::accept_async_with_config(stream, Some(super::server_ws_config())).await.expect("the upgrade");
            super::bridge_ws_server_with(ws, liveness)
        });
        (server, rt.block_on(connect).unwrap())
    }

    /// Fix round 3 (R3-M1): a client that is gone without closing (it sends nothing and answers no ping) is
    /// closed once nothing has been heard for the idle time, and the game is told (a Disconnect), as a QUIC
    /// connection is; before the fix only TCP noticed, after about 15 minutes. One that reads (so answers the
    /// pings) but sends nothing of its own stays.
    #[test]
    fn a_silent_websocket_client_is_closed_and_a_listening_one_is_not() {
        use crate::transport::ServerTransport;
        use futures_util::StreamExt as _;
        let liveness = super::WsLiveness { ping_every: Duration::from_millis(50), idle: Duration::from_millis(400) };
        assert_eq!(super::WsLiveness::DEFAULT.idle, Duration::from_secs(30));
        assert_eq!(super::WsLiveness::DEFAULT.ping_every, Duration::from_secs(5));
        let rt = rt();

        let (silent, _socket) = accepted_with(&rt, liveness);
        let since = std::time::Instant::now();
        assert!(wait_until(|| silent.is_closed()), "a silent client is closed");
        assert!(since.elapsed() >= liveness.idle, "not before the idle time");
        let mut told = false;
        while let Some(p) = silent.try_recv_from_client() {
            told |= crate::protocol::deserialize_header(&p).is_some_and(|(k, _)| k == crate::protocol::PacketType::Disconnect);
        }
        assert!(told, "the game is told");

        let (listening, socket) = accepted_with(&rt, liveness);
        let (_sink, mut stream) = socket.split();
        rt.spawn(async move { while stream.next().await.is_some() {} });
        std::thread::sleep(liveness.idle * 4);
        assert!(!listening.is_closed(), "a client that answers the pings stays");
        drop(listening);
        drop(silent);
        drop(rt);
    }

    /// The final security review, L11: a join the pending pool turns away is told why (a close frame with the
    /// words), and the game shows those words; before the fix the connection was dropped unanswered.
    #[test]
    fn a_join_the_pending_pool_turns_away_is_told_why() {
        let _guard = crate::save::WorldsRootGuard::new("ws-told");
        let port = 47143; // fixed, unusual; distinct from the tests above.
        let mut hs = HostedServer::start(0, "ws-told-world".into(), 7, 2, RemoteTransport::WebSocket { port })
            .expect("start dedicated WebSocket server");
        hs.set_ws_public_hosts(crate::signet::ws_host::PublicHosts::parse(&["127.0.0.1"], port).unwrap());
        std::thread::sleep(Duration::from_millis(400));

        let rt = rt();
        let _silent: Vec<_> = (0..crate::admission::pre_auth::PRE_AUTH_POOL)
            .map(|_| {
                rt.block_on(tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}")))
                    .expect("a silent socket upgrades")
                    .0
            })
            .collect();
        for _ in 0..20 {
            hs.tick();
            std::thread::sleep(Duration::from_millis(10));
        }
        let mut late = RemoteClient::connect_websocket(&format!("ws://127.0.0.1:{port}"), "Late", None)
            .expect("connect WebSocket client");
        let state = join_within(&mut hs, &mut late);
        hs.shutdown();
        assert_eq!(state, Err(crate::admission::pre_auth::Refusal::PoolFull.words().to_string()));

        // The words fit a close frame, and a close with none is an ordinary close.
        for refusal in [crate::admission::pre_auth::Refusal::PoolFull, crate::admission::pre_auth::Refusal::SourceFull] {
            assert!(refusal.words().len() <= 123);
        }
        assert!(super::close_reason_as_reject(None).is_none());
    }
}
