//! Kind-30063 Nostr release event — a second, server-less source for
//! `update_check`'s "what's the newest published build" question.
//!
//! NATIVE-ONLY, like the rest of the update-check machinery.
//!
//! ## Why this exists
//!
//! `update_check`'s only source used to be `docs.axenstax.org/download/
//! latest.json`, a single web host. Publishing to it goes over SSH to a box
//! whose sshd went unresponsive in 2026-09, leaving the manifest three
//! versions stale for days — the update path went inert even though the code
//! was fine. A release event on a Nostr relay needs no web server at all: the
//! event itself carries the version and the artefact's sha256/mirrors.
//!
//! ## Shape
//!
//! [`fetch_latest`] is a synchronous, blocking call, matching
//! `update_check::fetch_latest_version`'s shape exactly so `start_once` can
//! call the two back to back on the one worker thread it already spawns —
//! see that module's doc for why nothing here needs to touch the render
//! thread. Internally it builds its own current-thread tokio runtime, the
//! same "spawn a thread, build a runtime, block_on" idiom
//! `game_loop::native_join_sign_driver` uses —
//! there is no nested-runtime hazard here, because this function is always
//! called from a plain `std::thread::spawn` closure that has never entered a
//! tokio context, so building and blocking on a runtime directly is safe: no
//! extra thread hop needed.
//!
//! ## Trust
//!
//! An update channel is a way to hand somebody a binary. [`RELEASE_PUBKEY_HEX`]
//! is the one thing standing between "a signed release note" and "whatever
//! showed up on a relay" — [`parse_release_event`] verifies the signature AND
//! checks the author against it, and an event from any other key is dropped
//! whole, not partially trusted. The sha256 an event carries flows straight
//! into [`crate::update_check::AppImageRef`], and this signed event is the ONLY
//! authority `update_check::decide` accepts for the version, URL and sha256 of
//! an install — the unsigned HTTP manifest can only add a mirror URL held to
//! this signed hash (audit 2026-09-27).
//!
//! ## Freshness: the high-water mark
//!
//! A relay is not trusted to be current. One that holds back the newest release,
//! or replays an old signed one, could keep a player on a build with a known
//! flaw. So the highest verified release ever seen (version and event
//! `created_at`) is kept in the app's data directory ([`mark_path`]), and a
//! release below it is never offered, from any relay or from the site check
//! (`update_check::start_once`). Only a SIGNED event raises the mark, never the
//! unsigned manifest. A missing, unreadable or damaged mark file means no mark:
//! updates carry on as before. It is written atomically (temp file, fsync,
//! rename, fsync of the directory).
//!
//! The pinned key here MUST equal `RELEASE_PUBKEY_HEX` in
//! `tools/release/release-helpers.mjs` (the publish side) — see that
//! constant's doc comment for the ceremony that minted it and the
//! never-drift-silently rule between the two copies.

use nostr::prelude::*;

use crate::update_check::{self, AppImageRef, Latest};

/// The release-signing key. **Must match `RELEASE_PUBKEY_HEX` in
/// `tools/release/release-helpers.mjs`** — that is the ONLY other place this
/// value is allowed to live; the two must never drift, so if this ever
/// changes, change that file in the same commit (and vice versa). Minted by
/// the release key ceremony (`tools/release/new-release-key.mjs`) and pinned
/// 2026-09-06 — npub1efp7wgvdqwjsug9s0a2044v20n6wlxkp4zp78gqsgf26gesqu5pqksl8py.
///
/// `None` disables this update source entirely: an empty/placeholder value
/// must never be read as "trust nothing" in a way that accidentally trusts
/// everything, so every call site below treats `None` as "don't even ask a
/// relay", not as a filter that happens to match zero events. Now that the
/// key exists, this stays `Some` permanently — the pin IS the whole security
/// property here (an update channel that accepts any author is a way to hand
/// somebody a binary), so an event from any other author is still ignored
/// entirely by `parse_release_event` below, unconditionally.
pub const RELEASE_PUBKEY_HEX: Option<&str> =
    Some("ca43e7218d03a50e20b07f54fad58a7cf4ef9ac1a883e3a0104255a46600e502");

/// The kind-30063 release-manifest event's `d` tag — one addressable event
/// per app, replaced on each release rather than accumulating a feed of them.
const RELEASE_D_TAG: &str = "axenstax-appimage";

const RELEASE_KIND: u16 = 30063;

/// The most `url` tags read from one release event (the first is the primary
/// location, the rest mirrors).
const MAX_RELEASE_URLS: usize = 8;

// No relay list of its own: the release feed is read from the player's
// "Your relays" list (`GraphicsSettings.online_relays`), which defaults to
// `server_resolve::PUBLIC_DEFAULT_RELAYS`. `tools/release/` publishes to those
// same public defaults. A player who removes every public relay still learns of
// updates through the HTTPS check in `update_check` — there is deliberately no
// hidden fallback relay here.

/// Pull a `version` + [`AppImageRef`] out of one candidate kind-30063 event,
/// or `None` if it fails ANY check: wrong kind, bad signature, wrong `d` tag,
/// wrong author, or a missing/empty `version`/`x`/`url` tag. The signature
/// and author checks are NOT optional extras — `fetch_latest` also filters by
/// author server-side in the relay query, but a relay is not a trust
/// boundary, so this re-checks from scratch against the raw event exactly as
/// if the filter hadn't run.
///
/// `size` is read from the wire (per the event shape) but not carried further
/// — nothing downstream needs it, unlike `x` (verified in `self_update`) and
/// `url` (fetched in `self_update`).
fn parse_release_event(event: &Event, pinned_hex: &str) -> Option<Latest> {
    if event.kind.as_u16() != RELEASE_KIND {
        return None;
    }
    if event.verify().is_err() {
        return None;
    }
    if event.pubkey.to_hex() != pinned_hex {
        log::warn!(
            "[update] dropped release event from non-pinned author {}…",
            &event.pubkey.to_hex()[..12.min(event.pubkey.to_hex().len())]
        );
        return None;
    }
    if event.tags.identifier() != Some(RELEASE_D_TAG) {
        return None;
    }

    let tag_value = |name: &str| -> Option<String> {
        event.tags.iter().find_map(|t| {
            let v = t.as_slice();
            (v.first().map(String::as_str) == Some(name)).then(|| v.get(1).cloned()).flatten()
        })
    };

    let version = tag_value("version").filter(|v| !v.is_empty())?;
    let sha256 = update_check::normalize_sha256(&tag_value("x")?)?;
    // Every `url` tag is a download location, tried in order, and every one
    // is held to the signed sha256. The local filename (it only names the
    // `.part` temp file) is the first URL basename that is a safe AppImage
    // name, or else one derived from the signed hash, so a first `url` in the
    // bare Blossom form (`<server>/<sha256>`) no longer drops the release (the
    // 2026-12 security review).
    let urls: Vec<String> = event
        .tags
        .iter()
        .filter_map(|t| {
            let v = t.as_slice();
            (v.first().map(String::as_str) == Some("url")).then(|| v.get(1).cloned()).flatten()
        })
        .filter(|u| !u.is_empty())
        .take(MAX_RELEASE_URLS)
        .collect();
    let (url, mirrors) = urls.split_first()?;
    let filename = urls
        .iter()
        .filter_map(|u| u.rsplit('/').next())
        .find(|name| update_check::is_valid_appimage_filename(name))
        .map(str::to_string)
        .unwrap_or_else(|| format!("axenstax-engine_{}.AppImage", &sha256[..16]));
    // `self_update` builds its `.part` path from this name: never an unsafe one.
    if !update_check::is_valid_appimage_filename(&filename) {
        log::warn!("[update] release event gives no safe AppImage filename; ignoring it");
        return None;
    }
    let (url, mirrors) = (url.clone(), mirrors.to_vec());

    Some(Latest {
        version,
        appimage: Some(AppImageRef { filename, url, sha256, mirrors }),
    })
}

/// How long one relay has to open its socket and take the subscription. A
/// relay that accepts TCP and never finishes the TLS or WebSocket handshake
/// must not hold the update check (the 2026-12 security review).
const CONNECT_CAP: std::time::Duration = std::time::Duration::from_secs(5);
/// How long one relay has, after the subscription is sent, to answer it.
const QUERY_CAP: std::time::Duration = std::time::Duration::from_secs(8);
/// The whole lookup, every relay at once. Each relay is done well inside it
/// (`CONNECT_CAP + QUERY_CAP`); this is the backstop that guarantees the HTTPS
/// manifest check after it always runs.
const LOOKUP_CAP: std::time::Duration = std::time::Duration::from_secs(15);
/// The most events kept from one relay. The query asks for 10; a relay that
/// streams more is cut off there rather than held in memory until the cap.
const MAX_EVENTS_PER_RELAY: usize = 10;
/// The largest frame read from a relay. A release event is about 1 KiB.
const MAX_FRAME: usize = 64 * 1024;

fn socket_config() -> tokio_tungstenite::tungstenite::protocol::WebSocketConfig {
    tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME))
        .max_frame_size(Some(MAX_FRAME))
}

/// OWNER BOUNDARY (live relay). Open a one-shot subscription on `url` for
/// kind-30063 events from `pinned_hex` with `d = axenstax-appimage`,
/// collecting at most [`MAX_EVENTS_PER_RELAY`] events until EOSE or the
/// relay's deadline (`CONNECT_CAP + QUERY_CAP` from the start). The connect
/// and the send share [`CONNECT_CAP`]; a frame over [`MAX_FRAME`] closes the
/// socket and keeps what came before it. `nostr_frames::Frame::Wrap` is not
/// reused because naming a release event a "wrap" would be misleading.
async fn fetch_release_events(url: &str, pinned_hex: &str) -> Result<Vec<Event>, String> {
    use futures_util::{SinkExt, StreamExt};
    use tokio::time::{Instant, timeout_at};
    use tokio_tungstenite::tungstenite::Message;

    let start = Instant::now();
    let opened = start + CONNECT_CAP;
    let deadline = opened + QUERY_CAP;
    let (ws, _) = timeout_at(opened, tokio_tungstenite::connect_async_with_config(url, Some(socket_config()), false))
        .await
        .map_err(|_| format!("connect {url}: timed out"))?
        .map_err(|e| format!("connect {url}: {e}"))?;
    let (mut sink, mut stream) = ws.split();
    let sub_id = "rel";
    let req = serde_json::json!(["REQ", sub_id, {
        "kinds": [RELEASE_KIND],
        "authors": [pinned_hex],
        "#d": [RELEASE_D_TAG],
        "limit": MAX_EVENTS_PER_RELAY,
    }])
    .to_string();
    timeout_at(opened, sink.send(Message::Text(req.into())))
        .await
        .map_err(|_| "send: timed out".to_string())?
        .map_err(|e| format!("send: {e}"))?;

    let mut out = Vec::new();
    let _ = timeout_at(deadline, async {
        while out.len() < MAX_EVENTS_PER_RELAY {
            let Some(Ok(msg)) = stream.next().await else { break };
            let Message::Text(t) = msg else { continue };
            let Ok(serde_json::Value::Array(mut arr)) = serde_json::from_str::<serde_json::Value>(&t) else {
                continue;
            };
            match arr.first().and_then(|x| x.as_str()) {
                Some("EVENT") if arr.get(1).and_then(|x| x.as_str()) == Some(sub_id) && arr.len() > 2 => {
                    if let Ok(ev) = serde_json::from_value::<Event>(arr.swap_remove(2)) {
                        out.push(ev);
                    }
                }
                Some("EOSE") if arr.get(1).and_then(|x| x.as_str()) == Some(sub_id) => break,
                _ => {}
            }
        }
    })
    .await;
    Ok(out)
}

/// Query every relay in `relays` for the pinned author's release event and
/// return every event that verifies and is from the pinned author. The relays
/// are asked at once, so a slow one adds nothing to the others' time, and the
/// whole lookup ends by [`LOOKUP_CAP`]. A relay serving a stale copy is dealt
/// with by [`choose_release`]. Empty when every relay is unreachable or
/// nothing verifiable came back.
async fn collect_release_events(pinned_hex: &str, relays: &[String]) -> Vec<Event> {
    let asks = relays.iter().map(|url| async move {
        match fetch_release_events(url, pinned_hex).await {
            Ok(events) => events,
            Err(e) => {
                log::debug!("[update] relay {url} unreachable for release event: {e}");
                Vec::new()
            }
        }
    });
    let Ok(answers) = tokio::time::timeout(LOOKUP_CAP, futures_util::future::join_all(asks)).await else {
        log::debug!("[update] release lookup timed out");
        return Vec::new();
    };
    answers
        .into_iter()
        .flatten()
        .filter(|ev| ev.verify().is_ok() && ev.pubkey.to_hex() == pinned_hex)
        .collect()
}

/// The highest verified release seen so far: its version and the event's
/// `created_at`. Persisted by [`save_mark`]; see the module doc.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ReleaseMark {
    pub(crate) version: String,
    pub(crate) created_at: u64,
}

impl ReleaseMark {
    /// Ordering key: version first, then publish time. `None` for a version
    /// that does not parse (such a mark is never stored or honoured).
    fn key(&self) -> Option<([u32; 4], u64)> {
        Some((update_check::parse_version(&self.version)?, self.created_at))
    }

    /// True when a release with this `version` / `created_at` is OLDER than the
    /// mark: a lower version, or the same version published earlier. A higher
    /// version is never older, whatever its timestamp. An unparseable
    /// candidate is not judged here (the version comparison drops it later).
    fn is_older_than(&self, version: &str, created_at: u64) -> bool {
        let (Some((mark_v, mark_t)), Some(cand_v)) = (self.key(), update_check::parse_version(version)) else {
            return false;
        };
        cand_v < mark_v || (cand_v == mark_v && created_at < mark_t)
    }
}

/// Where the high-water mark lives: the app's own data directory.
fn mark_path() -> std::path::PathBuf {
    crate::data_dir::data_root().join("release_mark.json")
}

/// Read the mark. A missing, unreadable or damaged file is `None`: no mark,
/// never a refusal to update.
fn load_mark(path: &std::path::Path) -> Option<ReleaseMark> {
    let bytes = std::fs::read(path).ok()?;
    let mark: ReleaseMark = serde_json::from_slice(&bytes).ok()?;
    mark.key()?;
    Some(mark)
}

/// Write the mark atomically: temp file in the same directory, fsync, rename
/// over, fsync of the directory.
fn save_mark(path: &std::path::Path, mark: &ReleaseMark) -> Result<(), String> {
    use std::io::Write;
    let dir = path.parent().ok_or_else(|| "mark path has no parent directory".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let tmp = path.with_extension("json.tmp");
    let body = serde_json::to_vec(mark).map_err(|e| format!("encode mark: {e}"))?;
    let written = crate::fsync::open_written(std::fs::OpenOptions::new().create(true).truncate(true), &tmp).and_then(|mut f| {
        f.write_all(&body)?;
        crate::fsync::sync_written(&f)
    });
    if let Err(e) = written.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("write release mark: {e}"));
    }
    crate::self_update::sync_dir(dir);
    Ok(())
}

/// Pick the release to offer from `events`: verified, from the pinned author,
/// parseable, and not older than `mark`; of those, the latest `created_at` (the
/// addressable-event replacement rule). Returns it with the mark it implies.
fn choose_release(events: Vec<Event>, pinned_hex: &str, mark: Option<&ReleaseMark>) -> Option<(Latest, ReleaseMark)> {
    let mut best: Option<(Latest, ReleaseMark)> = None;
    for ev in events {
        if ev.verify().is_err() || ev.pubkey.to_hex() != pinned_hex {
            continue;
        }
        let Some(latest) = parse_release_event(&ev, pinned_hex) else { continue };
        let created_at = ev.created_at.as_secs();
        if mark.is_some_and(|m| m.is_older_than(&latest.version, created_at)) {
            log::warn!("[update] ignored a release older than one already seen ({})", latest.version);
            continue;
        }
        if best.as_ref().is_none_or(|(_, b)| created_at > b.created_at) {
            let new_mark = ReleaseMark { version: latest.version.clone(), created_at };
            best = Some((latest, new_mark));
        }
    }
    best
}

/// Load the mark from `path`, choose a release, and raise the stored mark if
/// this one is higher. A failed write is logged and the offer stands.
fn offer_release(events: Vec<Event>, pinned_hex: &str, path: &std::path::Path) -> Option<Latest> {
    let mark = load_mark(path);
    let (latest, new_mark) = choose_release(events, pinned_hex, mark.as_ref())?;
    if mark.as_ref().is_none_or(|m| new_mark.key() > m.key())
        && let Err(e) = save_mark(path, &new_mark)
    {
        log::warn!("[update] {e}");
    }
    Some(latest)
}

/// Drop `latest` (from the unsigned site manifest) when its version is below
/// `mark`. The site carries no `created_at`, so only the version is compared,
/// and it never raises the mark.
fn without_older_than_mark(latest: Option<Latest>, mark: Option<&ReleaseMark>) -> Option<Latest> {
    let latest = latest?;
    match mark {
        Some(m) if m.is_older_than(&latest.version, u64::MAX) => {
            log::warn!("[update] ignored a site manifest older than a release already seen ({})", latest.version);
            None
        }
        _ => Some(latest),
    }
}

/// The site check's answer, with anything below the stored mark dropped.
pub(crate) fn drop_below_stored_mark(latest: Option<Latest>) -> Option<Latest> {
    without_older_than_mark(latest, load_mark(&mark_path()).as_ref())
}

/// True when `version` is below the stored mark: the installer's last check.
pub(crate) fn version_is_below_stored_mark(version: &str) -> bool {
    load_mark(&mark_path()).is_some_and(|m| m.is_older_than(version, u64::MAX))
}

/// Synchronous entry point — see the module doc for why building a runtime
/// directly here (rather than hopping to another thread first) is safe.
/// Returns `None` immediately, with no network call at all, if
/// [`RELEASE_PUBKEY_HEX`] is ever reverted to `None` (e.g. a build with the
/// key deliberately stripped) — this source is disabled by construction
/// rather than by a runtime check, so there is no way to half-enable it.
pub fn fetch_latest(relays: &[String]) -> Option<Latest> {
    let pinned_hex = RELEASE_PUBKEY_HEX?;
    if relays.is_empty() {
        return None;
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    let events = rt.block_on(collect_release_events(pinned_hex, relays));
    offer_release(events, pinned_hex, &mark_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_SHA: &str = "988cb00c22c80df26bb4c3a5281f8ab5e36cf00c006798a3593b41149457b794";
    const _: () = assert!(REAL_SHA.len() == 64);

    /// Builds a signed kind-30063 event with the given tag values. Any of
    /// `sha`/`url` can be `""` to omit that tag entirely, for the
    /// missing-field tests.
    fn release_event(keys: &Keys, version: &str, sha: &str, url: &str) -> Event {
        let mut tags = vec![Tag::parse(["d", RELEASE_D_TAG]).unwrap()];
        if !version.is_empty() {
            tags.push(Tag::parse(["version", version]).unwrap());
        }
        if !sha.is_empty() {
            tags.push(Tag::parse(["x", sha]).unwrap());
        }
        tags.push(Tag::parse(["size", "123456"]).unwrap());
        if !url.is_empty() {
            tags.push(Tag::parse(["url", url]).unwrap());
        }
        EventBuilder::new(Kind::Custom(RELEASE_KIND), "release notes")
            .tags(tags)
            .sign_with_keys(keys)
            .unwrap()
    }

    #[test]
    fn a_well_formed_event_from_the_pinned_author_parses() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let url = "https://mirror.example/axenstax-engine_0.3.0_x86_64.AppImage";
        let ev = release_event(&keys, "0.3.0", REAL_SHA, url);

        let latest = parse_release_event(&ev, &pinned).expect("parses");
        assert_eq!(latest.version, "0.3.0");
        let r = latest.appimage.expect("appimage ref present");
        assert_eq!(r.sha256, REAL_SHA);
        assert_eq!(r.url, url);
        assert_eq!(r.filename, "axenstax-engine_0.3.0_x86_64.AppImage");
    }

    #[test]
    fn an_event_from_the_wrong_author_is_rejected() {
        let signer = Keys::generate();
        let pinned = Keys::generate().public_key().to_hex(); // a DIFFERENT key
        let ev = release_event(&signer, "0.3.0", REAL_SHA, "https://mirror.example/a.AppImage");
        assert_eq!(parse_release_event(&ev, &pinned), None);
    }

    #[test]
    fn an_event_missing_the_sha256_tag_is_rejected() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let ev = release_event(&keys, "0.3.0", "", "https://mirror.example/a.AppImage");
        assert_eq!(parse_release_event(&ev, &pinned), None);
    }

    #[test]
    fn an_event_missing_the_url_tag_is_rejected() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let ev = release_event(&keys, "0.3.0", REAL_SHA, "");
        assert_eq!(parse_release_event(&ev, &pinned), None);
    }

    #[test]
    fn a_malformed_sha256_is_rejected_same_as_the_http_path() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let ev = release_event(&keys, "0.3.0", "not-a-sha", "https://mirror.example/a.AppImage");
        assert_eq!(parse_release_event(&ev, &pinned), None);
    }

    #[test]
    fn a_tampered_event_fails_signature_verification() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let mut ev = release_event(&keys, "0.3.0", REAL_SHA, "https://mirror.example/a.AppImage");
        // Flip the content after signing — same id, now-invalid signature.
        ev.content = "tampered".to_string();
        assert_eq!(parse_release_event(&ev, &pinned), None);
    }

    #[test]
    fn a_wrong_d_tag_is_rejected() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let tags = vec![
            Tag::parse(["d", "some-other-app"]).unwrap(),
            Tag::parse(["version", "0.3.0"]).unwrap(),
            Tag::parse(["x", REAL_SHA]).unwrap(),
            Tag::parse(["url", "https://mirror.example/a.AppImage"]).unwrap(),
        ];
        let ev = EventBuilder::new(Kind::Custom(RELEASE_KIND), "")
            .tags(tags)
            .sign_with_keys(&keys)
            .unwrap();
        assert_eq!(parse_release_event(&ev, &pinned), None);
    }

    /// The release key ceremony has been run and the pubkey pinned — this
    /// source is live. Pins the exact value against silent drift as much as a
    /// same-repo test can: the OTHER copy lives in a separate JS runtime
    /// (`tools/release/release-helpers.mjs`) that this test cannot import, so
    /// this only catches an accidental edit here, not a mismatch between the
    /// two files — that's on the "must equal" doc comments on both constants.
    #[test]
    fn release_pubkey_hex_is_pinned_to_the_minted_release_key() {
        assert_eq!(
            RELEASE_PUBKEY_HEX,
            Some("ca43e7218d03a50e20b07f54fad58a7cf4ef9ac1a883e3a0104255a46600e502")
        );
    }


    #[test]
    fn an_unsafe_url_basename_never_becomes_the_filename() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        for url in ["https://mirror.example/payload.sh", "https://mirror.example/a%2F..%2Fb.AppImage"] {
            let ev = release_event(&keys, "0.3.0", REAL_SHA, url);
            let r = parse_release_event(&ev, &pinned).and_then(|l| l.appimage).expect("parses");
            assert!(update_check::is_valid_appimage_filename(&r.filename), "{url}: {}", r.filename);
            assert!(!url.ends_with(&r.filename), "{url}: the unsafe basename was used");
        }
    }

    fn release_with_urls(keys: &Keys, urls: &[&str]) -> Event {
        let mut tags = vec![
            Tag::parse(["d", RELEASE_D_TAG]).unwrap(),
            Tag::parse(["version", "0.3.0"]).unwrap(),
            Tag::parse(["x", REAL_SHA]).unwrap(),
        ];
        tags.extend(urls.iter().map(|u| Tag::parse(["url", u]).unwrap()));
        EventBuilder::new(Kind::Custom(RELEASE_KIND), "").tags(tags).sign_with_keys(keys).unwrap()
    }

    /// The publisher may list a bare Blossom URL (`<server>/<sha256>`) first:
    /// the release still parses, every URL is kept in order, and the filename
    /// comes from the first safe basename.
    #[test]
    fn a_bare_first_url_still_parses_and_keeps_every_url() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let bare = format!("https://blossom.example/{REAL_SHA}");
        let ext = format!("https://other.example/{REAL_SHA}.AppImage");
        let ev = release_with_urls(&keys, &[&bare, &ext]);
        let r = parse_release_event(&ev, &pinned).and_then(|l| l.appimage).expect("parses");
        assert_eq!(r.url, bare);
        assert_eq!(r.mirrors, vec![ext]);
        assert_eq!(r.filename, format!("{REAL_SHA}.AppImage"));
    }

    #[test]
    fn an_event_with_only_a_bare_url_gets_a_safe_derived_filename() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let bare = format!("https://blossom.example/{REAL_SHA}");
        let r = parse_release_event(&release_with_urls(&keys, &[&bare]), &pinned)
            .and_then(|l| l.appimage)
            .expect("parses");
        assert_eq!(r.url, bare);
        assert!(r.mirrors.is_empty());
        assert_eq!(r.filename, format!("axenstax-engine_{}.AppImage", &REAL_SHA[..16]));
        assert!(update_check::is_valid_appimage_filename(&r.filename));
    }

    // ---- relay bounds (the 2026-12 security review) ----

    use crate::test_relays::{MockRelay, eose_frame, event_frame};
    use std::time::{Duration, Instant};

    fn block_on<T>(f: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(f)
    }

    /// A relay that accepts TCP and never finishes the handshake neither holds
    /// the lookup nor hides a good relay listed after it.
    #[test]
    fn a_stalled_relay_does_not_hold_the_update_check() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let ev = release_at(&keys, "0.3.0", 1000);
        let silent = MockRelay::silent();
        let good = MockRelay::scripted(Duration::ZERO, move |sub, _| vec![event_frame(sub, &ev), eose_frame(sub)]);
        let t = Instant::now();
        let got = block_on(collect_release_events(&pinned, &[silent.url(), good.url()]));
        assert_eq!(got.len(), 1, "the good relay's event is returned");
        assert!(t.elapsed() < Duration::from_secs(12), "took {:?}", t.elapsed());

        // The public entry point: a lone silent relay ends in bound, so the
        // HTTPS manifest check that follows it always runs.
        let t = Instant::now();
        assert_eq!(fetch_latest(&[silent.url()]), None);
        assert!(t.elapsed() < Duration::from_secs(12), "took {:?}", t.elapsed());
    }

    /// A relay that streams matching events with no EOSE is cut off at ten.
    #[test]
    fn a_relay_flood_stops_at_ten_events() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let ev = release_at(&keys, "0.3.0", 1000);
        let flood = MockRelay::scripted(Duration::ZERO, move |sub, _| vec![event_frame(sub, &ev); 1000]);
        let t = Instant::now();
        let got = block_on(collect_release_events(&pinned, &[flood.url()]));
        assert_eq!(got.len(), MAX_EVENTS_PER_RELAY);
        assert!(t.elapsed() < Duration::from_secs(5), "took {:?}", t.elapsed());
    }

    /// A 1 MiB frame is never read into memory: the socket closes there and
    /// what came before it is kept.
    #[test]
    fn an_oversized_frame_is_not_read() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let (a, b) = (release_at(&keys, "0.3.0", 1000), release_at(&keys, "0.3.1", 1001));
        let big = format!("[\"NOTICE\",\"{}\"]", "x".repeat(1024 * 1024));
        let relay = MockRelay::scripted(Duration::ZERO, move |sub, _| {
            vec![event_frame(sub, &a), big.clone(), event_frame(sub, &b), eose_frame(sub)]
        });
        let t = Instant::now();
        let got = block_on(collect_release_events(&pinned, &[relay.url()]));
        assert_eq!(got.len(), 1, "only the event before the oversized frame");
        assert!(t.elapsed() < Duration::from_secs(5), "took {:?}", t.elapsed());
    }

    // ---- high-water mark ----

    fn scratch_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("axe_nostr_release_test_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        dir
    }

    /// A signed release event for `version` published at `created_at`.
    fn release_at(keys: &Keys, version: &str, created_at: u64) -> Event {
        let url = format!("https://mirror.example/axenstax-engine_{version}_x86_64.AppImage");
        EventBuilder::new(Kind::Custom(RELEASE_KIND), "release notes")
            .tags([
                Tag::parse(["d", RELEASE_D_TAG]).unwrap(),
                Tag::parse(["version", version]).unwrap(),
                Tag::parse(["x", REAL_SHA]).unwrap(),
                Tag::parse(["url", url.as_str()]).unwrap(),
            ])
            .custom_created_at(Timestamp::from_secs(created_at))
            .sign_with_keys(keys)
            .unwrap()
    }

    #[test]
    fn a_replayed_older_event_is_not_offered() {
        let dir = scratch_dir("replay");
        let path = dir.join("release_mark.json");
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();

        let current = offer_release(vec![release_at(&keys, "0.3.0", 2000)], &pinned, &path);
        assert_eq!(current.expect("the current release is offered").version, "0.3.0");

        // A relay replays an older, still validly signed release.
        assert_eq!(offer_release(vec![release_at(&keys, "0.2.0", 1000)], &pinned, &path), None);
        // The same version, earlier publish: also a replay.
        assert_eq!(offer_release(vec![release_at(&keys, "0.3.0", 1500)], &pinned, &path), None);
        // With the newer one present too, the newer one wins, whatever the order.
        let both = vec![release_at(&keys, "0.2.0", 1000), release_at(&keys, "0.3.0", 2000)];
        assert_eq!(offer_release(both, &pinned, &path).expect("offered").version, "0.3.0");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_newer_release_is_still_offered_and_raises_the_mark() {
        let dir = scratch_dir("raise");
        let path = dir.join("release_mark.json");
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();

        assert!(offer_release(vec![release_at(&keys, "0.3.0", 2000)], &pinned, &path).is_some());
        assert!(offer_release(vec![release_at(&keys, "0.3.1", 3000)], &pinned, &path).is_some());
        assert_eq!(load_mark(&path), Some(ReleaseMark { version: "0.3.1".into(), created_at: 3000 }));
        // A replay does not lower it.
        assert_eq!(offer_release(vec![release_at(&keys, "0.3.0", 2000)], &pinned, &path), None);
        assert_eq!(load_mark(&path), Some(ReleaseMark { version: "0.3.1".into(), created_at: 3000 }));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_mark_survives_a_restart() {
        let dir = scratch_dir("restart");
        let path = dir.join("nested").join("release_mark.json");
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();

        assert!(offer_release(vec![release_at(&keys, "0.3.0", 2000)], &pinned, &path).is_some());

        // "Restart": nothing in memory, only the file. It is whole JSON, and
        // no temporary is left beside it.
        assert_eq!(load_mark(&path), Some(ReleaseMark { version: "0.3.0".into(), created_at: 2000 }));
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["release_mark.json"]);
        assert_eq!(offer_release(vec![release_at(&keys, "0.2.9", 1900)], &pinned, &path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_unreadable_mark_does_not_stop_updates() {
        let keys = Keys::generate();
        let pinned = keys.public_key().to_hex();
        let ev = || vec![release_at(&keys, "0.3.0", 2000)];

        // Damaged contents.
        let dir = scratch_dir("damaged");
        let path = dir.join("release_mark.json");
        std::fs::write(&path, b"\x00not json at all").unwrap();
        assert_eq!(load_mark(&path), None);
        assert_eq!(offer_release(ev(), &pinned, &path).expect("offered").version, "0.3.0");
        assert_eq!(load_mark(&path), Some(ReleaseMark { version: "0.3.0".into(), created_at: 2000 }), "healed");

        // Valid JSON, nonsense version.
        std::fs::write(&path, br#"{"version":"banana","created_at":1}"#).unwrap();
        assert_eq!(load_mark(&path), None);
        assert!(offer_release(ev(), &pinned, &path).is_some());

        // The path is a directory: unreadable, and unwritable. Still offered.
        let as_dir = dir.join("dir_mark");
        std::fs::create_dir_all(&as_dir).unwrap();
        assert_eq!(load_mark(&as_dir), None);
        assert!(offer_release(ev(), &pinned, &as_dir).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_site_check_cannot_offer_a_version_below_the_mark() {
        let mark = ReleaseMark { version: "0.3.0".into(), created_at: 2000 };
        let site = |v: &str| Some(Latest { version: v.to_string(), appimage: None });
        assert_eq!(without_older_than_mark(site("0.2.9"), Some(&mark)), None);
        assert!(without_older_than_mark(site("0.3.0"), Some(&mark)).is_some());
        assert!(without_older_than_mark(site("0.3.1"), Some(&mark)).is_some());
        assert!(without_older_than_mark(site("0.2.9"), None).is_some(), "no mark, no refusal");
        assert_eq!(without_older_than_mark(None, Some(&mark)), None);
    }

    #[test]
    fn an_event_signed_by_another_key_never_counts_toward_the_mark() {
        let dir = scratch_dir("stranger");
        let path = dir.join("release_mark.json");
        let pinned = Keys::generate().public_key().to_hex();
        let stranger = Keys::generate();
        assert_eq!(offer_release(vec![release_at(&stranger, "99.0.0", 9999)], &pinned, &path), None);
        assert_eq!(load_mark(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
