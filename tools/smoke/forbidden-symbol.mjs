#!/usr/bin/env node
// Forbidden-symbol gate: prove the web bundle carries none of the native-only
// chat surface, and none of the feedback channel (mailbox / NIP-59 / /bug /
// /idea) the game no longer has (owner decisions: web 2026-10-01, native
// 2026-11-01).
//
// WHY THIS EXISTS
//
//   The web build is the anonymous local taster: no login, no multiplayer, no
//   Stash, no analytics, and (T0-4, 2026-10-05) OFFLINE: the page may talk only
//   to its own origin (CSP `connect-src 'self'`, pinned in the game site's
//   tests/test_offline_taster.py), so no relay / Blossom / Stash / Beacon code
//   and no `relay.trotters.cc` may be on the page or in its runtime JS. World chat would make it a service, and a service that
//   carries a child's words is the regulated thing this project is built not to
//   be (CLAUDE.md, red line 3). Compile-time `cfg` is what keeps chat out; this
//   gate is what proves the `cfg` is still doing its job after somebody
//   refactors in six months.
//
// WHAT IT CHECKS, AND WHAT IT DELIBERATELY DOES NOT
//
//   It checks the surface that is unambiguously native-only: the room plug (a
//   Node subprocess), guardian copy (NIP-17 over the family's relays), the
//   guardian policy file, and the custom URL scheme.
//
//   It also checks that no admin code and no network join reached the build
//   (Tier 3 S10a, decision 11): the household's file names, the whole-computer
//   record's path, and the markers only the removed browser join carried.
//
//   It also checks the feedback channel: the game has NO /bug, /idea
//   or mailbox. Markers are specific (never the bare word "mailbox" — wgpu's
//   `PresentMode::Mailbox` contains it). A second pass looks at the game site's
//   static JS (what index.html loads at runtime, which is NOT in the trunk dist)
//   for the retired mailbox/NIP-59 files and globals.
//
//   It does NOT check for the permission rule itself (`comms.rs`). That module
//   compiles on both targets ON PURPOSE — a permission rule compiled on one
//   target is a permission rule tested on one target — so its presence in the
//   bundle is correct, not a leak. Do not "tighten" this gate by adding it.
//
// THE CANARY
//
//   A grep that finds nothing is indistinguishable from a grep that cannot see.
//   If a future bundler minifies, mangles or compresses the payload out of
//   reach, every forbidden marker would silently stop matching and this gate
//   would print a confident pass forever. So it also looks for a string it
//   KNOWS is in the bundle, and fails if that is missing — the same principle
//   as check.sh's own header: a gate that skips itself is worse than no gate.

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { resolve } from "node:path";

const DIST = resolve(
  new URL(".", import.meta.url).pathname,
  "..",
  "..",
  "game",
  "engine",
  "dist",
);

// Markers that must NOT appear in a web build. Each carries the reason, which
// is printed on a hit so whoever broke it knows what boundary they crossed.
const FORBIDDEN = [
  ["kithmoot", "the room plug spawns a Node process; there is no such thing on web"],
  ["kithmoot-agent", "room keeper subprocess — native only"],
  ["guardian-policy", "the guardian-signed policy file is read from a native config dir"],
  ["axenstax-contacts:v1", "contacts import is native only"],
  ["ChatSayPacket", "chat on the transport is native only"],
  ["ChatDeliverPacket", "chat on the transport is native only"],
  ["/room invite", "room commands are native only"],
  ["haft-owner-proof", "agent ownership proof — native only"],
  ["axenstax://invite/", "online play by contact is native only — the web build is the anonymous local taster"],
  ["axenstax://keep", "Keep invite links and My Keeps are native only — the web build is the anonymous local taster"],
  ["signet:contacts:proj:", "Signet contacts sync (signet/contacts_wire) is native only"],
  ["signet-contacts:pairing-code:v1", "Signet contacts pairing is native only"],
  // Tier 3 S10a: the machine admin's records are native only (`admin.rs` and friends compile out of
  // wasm by a file-level cfg), and the web build has no network join (decision 11): a browser cannot
  // tell a local server from a stranger's same-origin one, so the wasm "Join Game" arm, the kiosk
  // auto-join and the browser's WebSocket client are gone.
  ["admin.json", "the household's admin record is a native profile file — no admin code reaches the web build"],
  ["grants.json", "the household's grants file is a native profile file — no admin code reaches the web build"],
  ["admin_session.json", "the permissions pairing's session file is native only — no admin code reaches the web build"],
  ["/etc/axenstax", "the whole-computer admin record's Linux path is native only — no admin code reaches the web build"],
  ["AXENSTAX_DEDICATED_WS", "the page global the web auto-join read — the web build has no network join"],
  ["Dedicated-server page detected", "the web kiosk auto-join's log line — the web build has no network join"],
  ["WebSocket::new(", "the browser WebSocket client — the web build has no network join"],
  // The feedback channel — removed (web 2026-10-01, native 2026-11-01).
  ["AxeMailbox", "the web lobby mailbox (mailbox.js) was removed — no feedback channel on web"],
  ["AxeNip59", "the web NIP-59 gift-wrap helper (nip59.js) was removed — no feedback channel on web"],
  ["axenstax_mailbox", "the engine<->JS mailbox bridge was removed — no feedback channel on web"],
  ["__axenstax_open_mailbox", "the engine<->JS mailbox bridge was removed — no feedback channel on web"],
  ["__axenstax_feedback_context", "the web feedback context hook (wasm_feedback.rs) was removed"],
  ["static/mailbox.js", "index.html must not load the removed mailbox script"],
  ["static/nip59.js", "index.html must not load the removed NIP-59 script"],
  ["Report a bug to the makers", "/bug is native only — it must not be compiled into the web build"],
  ["sending to the makers", "/bug and /idea are native only — their text must not be in the web build"],
  ["test-verdict", "Test Lab verdicts rode the removed web mailbox"],
  // Tier 3 S11 (decision 13; T8): the web makes and reads no marks or Plan files. These are the mark and
  // claim domains, the Plan file's own refusal words, the native files, the file's extension and the Drafting
  // Table's and host's native-only words. Pinned from the Rust side by
  // `the_web_build_contains_no_plan_file_or_gate_code` (plans_from_outside_tests.rs), which reads this list.
  // NOT "AxeNStax/plan-design/v1" and NOT "AxeNStax/plan-file-link/v1": the design hash and the chain-link
  // rule (`plan_wash.rs`) compile on both targets on purpose (a plaque copy rebuilds its chain on the web too).
  ["AxeNStax/plan-mark/v1", "the maker's mark is signed and checked on native only — the web makes and reads no marks"],
  ["AxeNStax/plan-claim/v1", "\"Show this is mine\" is native only — the web signs no claims"],
  ["AxeNStax/plan-shelf/v1", "leaving a drawing in a Library is native only — the web signs nothing"],
  ["That isn't a Plan file this game can open.", "a Plan from outside is admitted on native only (plan_file::decode's refusal) — the web opens no Plan files"],
  ["plan_marks.json", "a persona's mark secrets are a native profile file"],
  ["folio.json", "the folio is a native profile file — the web keeps no folio"],
  ["refused-marks.txt", "the host's refused marks are a native file — the web reads no marks"],
  ["axeplan", "the Plan file (.axeplan) is native only — the web opens and writes no Plan files"],
  ["Draw from your folio", "the Drafting Table's folio draw is native only"],
  ["Open a Plan file", "the Drafting Table's file open is native only"],
  ["Refuse this mark", "refusing a mark is native only — the web reads no marks"],
  ["plans-from-outside", "the plans_from_outside policy gates native file opens and folio draws only"],
  // Tier 3 S12a (J4): the web rides no line. The Gate's crossing and departure (gate_travel*, the D1
  // check `join_rules::crossing_verdict`), the arch window, the host's setter (gates_host) and the per-client
  // gate message (packet 84, `GateEnteredPacket`, its send and its read) compile out of wasm; these are their
  // words and the message's type name. Pinned from the Rust side by `the_web_build_contains_no_gate_crossing_code`
  // (plans_from_outside_tests.rs), which reads this list. NOT the blocks, the lines field, the layout, the
  // lamp's state, packet 83 or "A line to another world.": a web world loads a save with arches in it and
  // shows them dark.
  ["Visit them once by invite first, then the line opens.", "the departure check (D2) is native only — the web rides no line"],
  ["You're hosting. Others are here.", "the departure check (D10) is native only — the web rides no line"],
  ["Your guests on this screen would be left behind.", "the departure check (D10) is native only — the web rides no line"],
  ["This world has moved.", "the departure check (D9) is native only — the web rides no line"],
  ["The line needs 16 straight track up to the arch, ending under it.", "the departure check (D11) is native only — the web rides no line"],
  ["One line runs from here. A Station lets a place hold more.", "the departure check (D4) is native only — the web rides no line"],
  ["The line closed. Your world is saved.", "the crossing (D9) is native only — the web rides no line"],
  ["Your world is in your world list.", "the way home (D8) is native only — the web rides no line"],
  ["Railway travel is switched off on this computer.", "the crossing's railway check (D1, crossing_verdict) is native only"],
  ["Riding the line to {}.", "the Travelling screen is native only — the web rides no line"],
  ["No line runs from this arch yet.", "the arch window (D13) is native only — the web sets no line"],
  ["The line runs to {}.", "the arch window (D13) is native only — the web sets no line"],
  ["The lamp is lit. Ride a cart through to travel.", "the arch window (D13) is native only — the web sets no line"],
  ["Add a Kin or Kith contact first.", "the arch window (D13) is native only — the web sets no line"],
  ["Set a line", "the arch window's setter (D13, gates_host) is native only — the web sets no line"],
  ["Clear the line", "the arch window (D13) is native only — the web sets no line"],
  ["GateEnteredPacket", "the per-client gate message (packet 84) is native only — the web joins nobody"],
  // Tier 3 S6b-1 (B6): a joined seat's take of a plaque's Plan (plan_take_client, plan_copy_client) compiles out
  // of wasm: the web joins nobody. These are the take's two sign-in commit labels.
  ["plan copy take", "a joined seat's Plan take (S6b-1) is native only — the web joins nobody"],
  ["plan copy folio", "a joined copy's folio entry (S6b-1) is native only — the web keeps no folio"],
  // Fix round (B4-B9 review): the packet-81 wire types (plan_body_wire) and the joined window's button state.
  ["PlanBodyRequest", "packet 81's read request (S6b-1, plan_body_wire) is native only — the web joins nobody"],
  ["PlanBodyReply", "packet 81's head, chunk and refusal (S6b-1, plan_body_wire) are native only — the web joins nobody"],
  ["Taking a copy...", "the joined plaque window's button (S6b-1, B8) is native only — the web joins nobody"],
  // Tier 3 S6b-2: packet 86 (plan_upload_wire, plan_upload_client, the host's plan_upload*) and packet 81's
  // marked head are cfg'd off wasm, so their serde names must not reach the bundle. (The client's build record
  // is `PlanBuildsClient` in plan_build_client.rs, native only, with no serde or Debug name to scan for.)
  ["PlanUploadUp", "packet 86's head, chunk and cancel (S6b-2, plan_upload_wire) are native only — the web joins nobody"],
  ["PlanUploadDown", "packet 86's ack, quote and refusal (S6b-2, plan_upload_wire) are native only — the web joins nobody"],
  ["MarkedHead", "packet 81's marked head (S6b-2, plan_body_wire) is native only — the web joins nobody"],
  ["Auto build isn't open to this seat here.", "the joined Plan Build panel (S6b-2, plan_build_panel) is native only — the web joins nobody"],
  // Tier 3 S9-9: the joined Great Works window (packet 85). The client's arm is cfg'd off wasm and no web code
  // builds a reply, so the reply type's serde name must not reach the bundle.
  ["WorkReply", "the joined Great Works window (packet 85) is native only — the web joins nobody"],
  // The public skin-publish path (S0): the only code that would write a player's
  // key into a public post. Bundle only: the site's static cloud.js keeps a
  // throwing stub of this name on purpose (test_offline_taster.py), and the
  // static-JS second pass uses FORBIDDEN_STATIC_MARKERS, which does not list it.
  ["axenstax_openstash_publish", "the public skin-publish extern was removed — nothing in the web build may call it"],
];

// The game site's runtime JS (served at /static/*, loaded by index.html). Not in
// the trunk dist, so scanned separately. Vendored bundles are skipped.
const SITE_STATIC = resolve(
  new URL(".", import.meta.url).pathname,
  "..",
  "sites",
  "game",
  "static",
);
const FORBIDDEN_STATIC_FILES = [
  "mailbox.js",
  "nip59.js",
  // T0-4 offline taster: the Stash/relay/Beacon/identity glue, all deleted.
  "beacon.js",
  "relay-query.js",
  "persona-handle.js",
  "noble-curves.js",
  "_debug-monitor.js",
];
// Paths (relative to the game site's static dir) that must not exist, even in a
// subdirectory — the vendored Stash / relay / Beacon / NIP-46 bundles.
const FORBIDDEN_STATIC_PATHS = [
  "vendor/stash.iife.js",
  "vendor/relay.iife.js",
  "vendor/beacon.iife.js",
  "vendor/nostr-tools-nip46.iife.js",
];
const FORBIDDEN_STATIC_MARKERS = [
  "AxeMailbox",
  "AxeNip59",
  "axenstax_mailbox",
  "__axenstax_mailbox_enqueue",
  "__axenstax_open_mailbox",
];

// Offline-taster markers (T0-4). Checked in the page (trunk's dist/index.html AND
// the game/engine/index.html source) and in the site's runtime static JS. NOT in
// the .wasm: `relay.trotters.cc` legitimately survives there as the
// FORBIDDEN_RELAY_HOST lint constant (world_room.rs), which exists to REFUSE it.
const OFFLINE_MARKERS = [
  ["relay.trotters.cc", "the web taster is offline — it must not name any AxeNStax relay (red line 2)"],
  ["axenstax-relay", "the relay <meta> tag fed the removed Stash/Beacon relay clients"],
  ["AxeStash", "the Stash cloud-save SDK was removed from the web build"],
  ["AxeRelay", "the Nostr relay client bundle was removed from the web build"],
  ["AxeBeacon", "the Beacon sharing SDK was removed from the web build"],
  ["AxeCloud", "the web cloud-save client (cloud.js AxeCloud) was removed"],
  ["AxeNostrNip46", "the NIP-46 bunker-signer bundle was removed — no web sign-in"],
  ["AxeHandle", "the persona-handle relay lookup was removed — no web identity"],
  ["AxeNoble", "noble-curves only served the removed Beacon/persona verification"],
  ["__axenstax_get_signer", "no signer exists on web — nothing defines or may call it"],
  ["stash.iife", "index.html must not load the Stash bundle"],
  ["relay.iife", "index.html must not load the relay-client bundle"],
  ["beacon.iife", "index.html must not load the Beacon bundle"],
  ["nostr-tools-nip46", "index.html must not load the NIP-46 bundle"],
  ["static/beacon.js", "index.html must not load the removed Beacon glue"],
  ["static/relay-query.js", "index.html must not load the removed relay-query bridge"],
  ["static/persona-handle.js", "index.html must not load the removed persona-handle lookup"],
  ["static/noble-curves.js", "index.html must not load the removed noble-curves loader"],
];
// The game page SOURCE (trunk input). dist/index.html is scanned with the bundle.
const PAGE_SOURCE = resolve(
  new URL(".", import.meta.url).pathname,
  "..",
  "..",
  "game",
  "engine",
  "index.html",
);

// Strings we know are in any real bundle. If none is found, the gate cannot see
// into the payload and must fail rather than pass.
const CANARIES = ["axenstax", "wasm"];

function bundleFiles() {
  let names;
  try {
    names = readdirSync(DIST);
  } catch {
    console.error(
      `FAIL: no trunk output at ${DIST} — run \`trunk build\` first.\n` +
        "This gate cannot pass without a bundle to inspect.",
    );
    process.exit(1);
  }
  const files = [];
  for (const name of names.sort()) {
    const path = resolve(DIST, name);
    if (!statSync(path).isFile()) continue;
    if (!/\.(wasm|js|html|css)$/.test(name)) continue;
    files.push({ name, path });
  }
  if (files.length === 0) {
    console.error(`FAIL: ${DIST} holds no .wasm/.js/.html/.css to inspect.`);
    process.exit(1);
  }
  return files;
}

const files = bundleFiles();
let canaryFound = false;
const hits = [];
let totalBytes = 0;

for (const { name, path } of files) {
  const buf = readFileSync(path);
  totalBytes += buf.length;
  // latin1 keeps every byte addressable as a character, so a marker embedded in
  // a .wasm data section matches just as it would in .js.
  const text = buf.toString("latin1").toLowerCase();

  for (const canary of CANARIES) {
    if (text.includes(canary)) canaryFound = true;
  }
  for (const [marker, why] of FORBIDDEN) {
    if (text.includes(marker.toLowerCase())) {
      hits.push({ name, marker, why });
    }
  }
  if (name.endsWith(".html")) {
    for (const [marker, why] of OFFLINE_MARKERS) {
      if (text.includes(marker.toLowerCase())) {
        hits.push({ name, marker, why });
      }
    }
  }
}

// --- Page source (what trunk builds the dist page from) ---------------------
if (existsSync(PAGE_SOURCE)) {
  const text = readFileSync(PAGE_SOURCE, "latin1").toLowerCase();
  for (const [marker, why] of OFFLINE_MARKERS) {
    if (text.includes(marker.toLowerCase())) {
      hits.push({ name: "game/engine/index.html", marker, why });
    }
  }
}

// --- Second pass: the game site's static JS -------------------------------
for (const name of readdirSync(SITE_STATIC).sort()) {
  const path = resolve(SITE_STATIC, name);
  if (!statSync(path).isFile()) continue;
  if (FORBIDDEN_STATIC_FILES.includes(name)) {
    hits.push({
      name: `sites/game/static/${name}`,
      marker: name,
      why: "this retired web feedback file must not exist — the browser build has no feedback channel",
    });
    continue;
  }
  if (!name.endsWith(".js")) continue;
  const text = readFileSync(path, "latin1");
  for (const [marker, why] of OFFLINE_MARKERS) {
    if (text.includes(marker)) {
      hits.push({ name: `sites/game/static/${name}`, marker, why });
    }
  }
  for (const marker of FORBIDDEN_STATIC_MARKERS) {
    if (text.includes(marker)) {
      hits.push({
        name: `sites/game/static/${name}`,
        marker,
        why: "web feedback/mailbox bridge — removed, the browser build has no feedback channel",
      });
    }
  }
}

for (const rel of FORBIDDEN_STATIC_PATHS) {
  if (existsSync(resolve(SITE_STATIC, rel))) {
    hits.push({
      name: `sites/game/static/${rel}`,
      marker: rel,
      why: "this retired Stash/relay/Beacon/identity bundle must not exist — the web taster is offline",
    });
  }
}

const mib = (totalBytes / 1024 / 1024).toFixed(2);
console.log(
  `Scanned ${files.length} bundle file(s), ${mib} MiB, for ${FORBIDDEN.length} forbidden markers (+${OFFLINE_MARKERS.length} offline-taster markers on the page and its JS).`,
);

if (!canaryFound) {
  console.error(
    "\nFAIL: canary string not found in the bundle.\n" +
      "This gate could not see into the payload, so its 'no forbidden markers'\n" +
      "result means nothing. Something changed about how the bundle is built or\n" +
      "encoded — fix the gate before trusting a pass.",
  );
  process.exit(1);
}

if (hits.length > 0) {
  console.error("\nFAIL: native-only or networked surface (chat / feedback / relay / Stash) found in the web build:\n");
  for (const h of hits) {
    console.error(`  ${h.name}: "${h.marker}"`);
    console.error(`    ${h.why}`);
  }
  console.error(
    "\nThe web build is the anonymous local taster. Chat, the room plug and\n" +
      "guardian copy are native only, by cfg. The feedback channel is gone\n" +
      "everywhere. Something is no longer gated — see docs/foundations/2026-09-05-world-chat.md §6.",
  );
  process.exit(1);
}

console.log("OK: no native-only chat/feedback surface and no relay/Stash/Beacon code in the web build (canary seen).");
