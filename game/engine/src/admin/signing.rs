//! The permissions pairing (QR only) and asking it to sign a household record.

use std::path::{Path, PathBuf};

use nostr::{Event, NostrSigner};
use signet_nip46_client::{BunkerSession, SessionOptions, SignScope};

use super::records::{Request, ADMIN_RECORD_KIND};

/// The signer-visible app name of the permissions pairing (never the player's "Axe'n'Stax").
pub const PERMISSIONS_APP_NAME: &str = "Axe'n'Stax permissions";

/// The allow list of the permissions pairing: the household record kind and nothing else.
pub fn permissions_scope() -> SignScope {
    SignScope::kinds([ADMIN_RECORD_KIND])
}

/// The permissions pairing's own session file (never `signet_session.json`).
pub fn admin_session_path() -> PathBuf {
    crate::data_dir::profile_dir().join("admin_session.json")
}

/// Begin the permissions pairing (QR only): the `nostrconnect://` URI to show and the pending
/// session, which asks the signer for [`ADMIN_RECORD_KIND`] only. There is no paste path: a
/// `bunker://` URI cannot carry `perms`. Offline until the session is first used.
pub fn begin_permissions_qr<I: IntoIterator<Item = String>>(
    relays: I,
) -> Result<(String, BunkerSession), signet_nip46_client::Error> {
    BunkerSession::pair_nostrconnect(
        relays,
        PERMISSIONS_APP_NAME,
        SessionOptions::default(),
        permissions_scope(),
    )
}

/// Restore the permissions pairing from `path`. `Ok(None)` when there is no file. A session the
/// signer was not asked to scope (an unscoped file, or one paired for other kinds) is refused: the
/// permissions pairing is QR only.
pub fn restore_permissions_session(path: &Path) -> Result<Option<BunkerSession>, String> {
    let Some(session) =
        crate::signet::native_signer::restore_signer_from(path, SessionOptions::default(), permissions_scope())?
    else {
        return Ok(None);
    };
    if !session.signer_scoped() {
        return Err("the permissions pairing is QR only; pair it again by QR".to_string());
    }
    Ok(Some(session))
}

/// Ask the permissions pairing to sign `req`: the production entry point. Only a QR permissions
/// pairing (scoped by the signer, allow list exactly [`permissions_scope`]) is asked; anything
/// else is refused before the first call to the signer (`get_public_key` included).
pub async fn sign_request(session: &BunkerSession, req: &Request) -> Result<Event, String> {
    if !session.signer_scoped() || session.allow_list() != &permissions_scope() {
        return Err("only the permissions pairing (paired by QR) signs household records".to_string());
    }
    sign_request_with(session, req).await
}

/// Ask `signer` to sign `req` (a local `Keys` in tests), and accept only the record asked for: the
/// returned event must be exactly the expected one (kind, tags, content, time and the signer's key,
/// so the same id) with a valid signature.
pub(crate) async fn sign_request_with<S: NostrSigner>(signer: &S, req: &Request) -> Result<Event, String> {
    let pk = signer.get_public_key().await.map_err(|e| e.to_string())?;
    let mut expected = req.unsigned(pk)?;
    let expected_id = expected.id();
    let ev = signer.sign_event(expected.clone()).await.map_err(|e| e.to_string())?;
    if ev.verify().is_err() {
        return Err("the signer's answer does not verify".to_string());
    }
    let same = ev.id == expected_id
        && ev.pubkey == expected.pubkey
        && ev.kind == expected.kind
        && ev.created_at == expected.created_at
        && ev.content == expected.content
        && ev.tags == expected.tags;
    if !same {
        return Err("the signer returned a different record from the one shown".to_string());
    }
    Ok(ev)
}
