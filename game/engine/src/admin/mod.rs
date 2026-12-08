//! Tier 3 S10a (G1): the machine admin and the household's signed records.
//!
//! Spec: `docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md` §7.3 to §7.5, and
//! the build plan's S10 section (decisions 1, 2, 6, 7, 13). The game asks "who signed this?", never
//! "is this a child?": everything here is a record signed by a persona, checked by signature.
//!
//! - **Records.** One event kind, [`ADMIN_RECORD_KIND`], carries every household record; its `role`
//!   tag says which ([`Role`]). The game shows the request on its own screen first (who, what, once
//!   or always) with a four-word **check phrase** derived from the record's canonical fields
//!   ([`Request::check_phrase`]); the same phrase is in the record's readable content, and
//!   [`verify_record`] refuses a record whose content is not exactly the request it carries.
//! - **Who signs.** Records are signed over the separate **permissions pairing**
//!   ([`permissions_scope`], app name [`PERMISSIONS_APP_NAME`], session file
//!   `profile/admin_session.json`), never the player's play pairing (whose allow list cannot sign
//!   this kind). The permissions pairing is QR only: [`restore_permissions_session`] refuses a
//!   session the signer was never asked to scope.
//! - **Membership.** The first claim is an atomic transition from zero admins: a self-signed
//!   `admin-claim` is accepted only while no admin exists. Every later `admin-add` / `admin-remove`
//!   verifies against the membership trusted before it ([`fold_membership`]). The last admin cannot
//!   be removed by a record; recovery is the file's removal ([`RECOVERY_TEXT`]).
//! - **Where it lives.** The system record (Linux `/etc/axenstax/admin.json`, Windows
//!   `%ProgramData%\axenstax\admin.json`) is read first and, when present, the per-user
//!   `profile/admin.json` is ignored. S10a has the reader only; nothing writes the system record.
//!   Grants, approvals, limits and the approval switch live in `profile/grants.json` (0600, atomic).
//!   `Once` grants are held in memory only and end when the game closes.
//! - **Order.** Every kept row carries a sequence number shared by both files, and the records are
//!   folded in that order: each is judged by the membership in force when it was accepted. Removing
//!   an admin ends their grants, approvals, "admins I know" and switch-off for good; their revokes,
//!   limits and switch-on keep counting until a remaining admin signs otherwise (D-G1-1).
//! - **Fail closed.** A file that cannot be read, or holds a damaged row, is never read as empty:
//!   an unreadable membership locks the household (administered, nobody is an admin, no claim), an
//!   unreadable `grants.json` is the restricted policy (every limit on, no grant), and neither file
//!   is written over until it is fixed.
//! - **Writers** hold one advisory lock (`profile/household.lock`) from the re-read through the
//!   durable write; **readers** re-read whenever either file changed ([`HouseholdStore::household`]).
//! - **The install id never leaves this machine.** Records carry [`install_commitment`] instead.
//!
//! Native only: none of this reaches the web build.
#![cfg(not(target_arch = "wasm32"))]
// S10a G1 builds the records, verifier and store; their callers are G2b (the persona gate),
// G3 (limits at the entry points, chat) and G4 (the admin page and permissions pairing UI).
#![allow(dead_code)]

/// The one line every player-facing page may say about recovery (§7.3). The steps live in the spec
/// and the operator's reference only.
pub const RECOVERY_TEXT: &str =
    "If you lose your signer, whoever administers this computer can reset the game's admin.";

mod once;
mod paths;
mod records;
mod signing;
mod store;
mod verify;

// The folder's public surface, exactly as `admin.rs` had it (some names have no caller yet).
#[allow(unused_imports)]
pub use once::end_once_grants;
#[cfg(test)]
pub(crate) use once::end_once_grants_at;
#[allow(unused_imports)]
pub use paths::{system_record_path, AdminPaths};
#[allow(unused_imports)]
pub use records::{chat_copy_relays_ok, CHAT_COPY_MAX_RELAYS, install_commitment, short_key, Body, Request, Role, ADMIN_RECORD_KIND};
#[allow(unused_imports)]
pub use signing::{
    admin_session_path, begin_permissions_qr, permissions_scope, restore_permissions_session, sign_request,
    PERMISSIONS_APP_NAME,
};
#[allow(unused_imports)]
pub(crate) use signing::sign_request_with;
#[allow(unused_imports)]
pub use store::{ClearOutcome, Household, HouseholdStore, Source};
#[allow(unused_imports)]
pub use verify::{fold_membership, verify_record, AdminEntry, Membership, RecordError, VerifiedRecord};
// What the test modules below reach through `use super::*`: the file rows, and the names this
// module used before it was split into a folder.
#[cfg(test)]
use records::parse_request;
#[cfg(test)]
use store::{AdminFile, GrantsFile, Row, ADMIN_FILE_VERSION, GRANTS_FILE_VERSION};
#[cfg(test)]
use nostr::{Event, PublicKey};
#[cfg(test)]
use sha2::Sha256;
#[cfg(test)]
use std::path::Path;

#[cfg(test)]
#[path = "../admin_test_rig.rs"]
pub(crate) mod test_rig;

#[cfg(test)]
#[path = "../admin_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../admin_store_tests.rs"]
mod store_tests;
