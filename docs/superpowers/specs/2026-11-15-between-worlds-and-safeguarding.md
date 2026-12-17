# Between worlds, and safeguarding: open Plans, the maker's mark, the railway Gate, household controls

Status: BUILD SPEC, 2026-11-15. Companion to `2026-11-15-living-world-tier3-the-turn.md` and
`2026-11-15-living-world-tier3-works-and-blimp.md`. **S6a (§2, local seats) is built (2026-11-25); the rest is not built.** Tags: **[O]** owner-decided, **[D]** delegated,
**[P]** proposal and default. Revised later the same day: §7 and §8 now describe the **machine admin** and signed
grants (the owner's single-install decisions); nothing here waits on the identity layer. Voice is parked (B19).

The principle (owner, 2026-11-15): **only people and ideas cross between worlds, never materials.** Every world
holds all it needs to reach plenty by itself. Moving people and know-how is what speeds it up.

## 0. Calls taken

- **B1 [O]. People and ideas cross; materials never do.**
- **B2 [O]. Plans are always open.** Anyone who can see a built thing may take its Plan. There is no option to close
  a Plan and no time limit. [P] The one exception is a host's own world, not the maker's choice: a host may refuse a
  listed mark's Plans there, and a dedicated server refuses Plans from outside by default (§3.6); put to the owner.
- **B3 [O]. No AxeNStax catalogue.** Plans spread as built things seen in worlds, as files passed between people,
  and as libraries that players host. A forked "library world" is fine.
- **B4 [O]. A name stays in its world; a mark travels.** A Plan that leaves a world carries no name and no
  identity key. It carries a one-off maker's mark.
- **B5 [O]. Washed by default for everyone**, adults included, because the game never collects age. A name attaches
  to a Plan that travels only by a deliberate, signed step up. (First recorded as "only when upstream identity can
  vouch for an adult or a guardian's agreement"; revised by the owner the same day to **off by default, turned
  on as its own line by the machine's admin**, §7.5, B20.)
- **B6 [O]. What a world says about itself is not trusted elsewhere.** Keepsakes, standing and build counts stay in
  their world. Only what a person signed themselves can travel.
- **B7 [O]. Worlds join by railway.** A Gate arch at the end of a straight run of track, crossed at speed; a signal
  lamp; ordinary ground behind the arch; both hosts build an end and the line runs only while both agree.
- **B8 [O]. By default a player may visit only worlds hosted by their own contacts.** Friend-of-a-friend travel is
  a step up that needs an admin's grant, as B5.
- **B9 [O]. Safeguarding is built in, not bolted on**, and is in place before anything carries a name out of a
  world and before the railway.
- **B10 [P]. The mark lives beside the Plan, never inside it.** `PlanData` does not change. (Its hash covers the
  author field, and any change to its layout orphans every stored Plan body.)
- **B11 [P]. The first railway needs no new trust machinery.** A Gate is a doorway to the join-by-contact that is
  already built. Host-signed letters and visas are a later slice (§5.6).
- **B12 [O]. One install, one safe default, steps up by signature.** No separate adult edition (§7.1).
- **B13 [O]. Withdrawn.** The PIN Family lock of the first draft is replaced by the machine admin (§7.3, §7.9).
- **B14 [O]. Every install can have an admin**, set through sign-in, in the same place as install and settings.
  Changes to what a player may do are signed by the admin: once, always, or revoked. Least friction for an adult
  with their own signer. The word is "admin".
- **B15 [O]. The whole-computer lock is optional.**
- **B16 [O]. Guests.** The machine admin decides whether guests are allowed: Off, Local game only, or Local game
  plus the guest's own grants (default: Local game only). A guest must be an approved contact of a player on that
  machine. A guest's profile, worlds and travelled grants come only from the guest's own Keep; with no Keep the
  guest plays the local game. Anything beyond the local game comes only from a grant signed at home by the guest's
  own admin, never from the host and never automatically. Such a grant counts on someone else's machine only if
  its signer is in that machine's admin's "admins I know" list ("I know Sam's mum"; keys only).
- **B17 [O]. Interim: only contacts an admin has signed off count** for a non-admin player's online play and
  joining and for guest sign-in; a look-alike name with a different key is called out.
- **B18 [O]. The principle: facilitate, do not enforce.** The parent is responsible for what a child installs and
  for the child's identity. Permission requests go to the right person.
- **B20 [O]. Every step up is its own line item, off by default.** There is never an "open everything", for
  anyone. A name on a travelling Plan is one such line: off unless the admin turns that line on.
- **B21 [O]. No parent link is ever proved to the game.** Nothing may imply that an identity key belongs to a
  child. A key is a key. The game stores grants and lists of keys, never a relationship. (The unused advisory
  `is_child` field on a contact row is removed by the slice that builds this.)
- **B22 [O]. Typed chat with people who are not contacts is one more admin line, off by default.** An admin who
  judges a player old enough and responsible enough may turn it on (a friend of a friend on a server is a fair
  case). This knowingly replaces the 2026-09-28 ruling that chat could not be raised by a signature a person can
  name for themselves; the slice that builds it updates `CLAUDE.md` and the world-chat foundation doc.
- **B23 [O]. The Bitcoin switch is a reserved slot only.** `Sats` exists only as a variant of the capability enum,
  denied like every other step up by the generic deny test; nothing else is done for it: no admin line, no grant
  path, no request, no test of its own and no work. The existing flag is left alone. (Owner: Bitcoin is very low
  priority while the game turns to plenty.)
- **B24 [O]. A server is reached through contacts or a Keep, on every machine.** No joining a stranger's server
  by typing its address; the way in is the operator being a contact, or a Keep (§7.5). The one exception is play
  on the local network, which B29 settles.
- **B25 [O]. Lean into a player's own hardware (the Keep).** A Keep is the owner's always-on box; the transport
  the game already uses for hosted play (Fray) is part of it, and so is Bothy, the owner's identity and backup
  service; a person's Stash lives in it when they have one, and it runs the owner's private relay. **Some
  features may depend on having a Keep**,
  on purpose, as the reason to run one. Storing things on public relays is a stopgap of unknown life, never the
  design. A Keep is shared with **chosen contacts the owner knows**, not with every contact and never broadly.
  In time a community is a network of Keeps. Decided so far: the Library Great Work needs a
  world that stays on, on a Keep or a dedicated server (W15); carrying your
  profile and grants to someone else's machine needs a Keep (§7.6); the railway does not, and gains an
  always-open line from one (B26). Which features depend on a Keep is decided feature by feature (§5
  for the railway); nothing AxeNStax runs is ever in that path.
- **B26 [O]. An arch does not need a Keep; a Keep makes the line always open.** Two players, in one house or far
  apart, may join their worlds for an afternoon: the line runs while both worlds are up. (The owner first said
  arches depend on Keeps, then revised it the same day.) An arch in a world that lives on a Keep **looks slightly
  different**, so a rider can tell a line that is always there from one that is there while its host plays.
  Rails, track and carts work in every world as they do now.
- **B27 [O]. Public relays introduce people; they never hold anything.** No world, profile, grant, Plan or
  backup is stored on a server the player does not own. A person's things live on their own machine or on their
  own Keep. The short sealed handshake that lets two players find each other, and sign-in, may still pass over the
  player's chosen public relays, because nothing rests there; without that, a person with no Keep could not play
  online with a friend at all. When a Keep exists, its private relay carries that handshake for its owner and
  their chosen contacts. Consequence for what is built: the world backup switch on the worlds screen ("Keep in
  your Stash") backs up to the player's own Keep or does nothing; any path that stores on a public server is
  removed by the slice that takes this up (§1a).
- **B28 [O]. A simple arch early, the Station for a junction.** Any two friends can join their worlds from the
  first day with one arch each; the Station Great Work lets a place hold several lines and become a junction in
  a network.
- **B29 [O]. Local-network play is off by default on a machine with an admin, as its own line; a machine with no
  admin is unchanged.** (Owner, 2026-11-16.) The line is the capability `LanPlay` (§7.5), the admin's to turn on, one
  signature, like every other step up. On a machine nobody administers, play on the local network works as it always
  has.
- **B19 [O]. Voice is wanted but parked.** It will be its own permission, hearing and speaking separate, approved
  contacts only. It is specified and built after the rest of this work and the Keep are settled
  (`2026-11-15-voice.md` is the parked draft). Nothing in this spec depends on it.

## 1. Privacy fixes that stand alone (slice S0)

These are defects today, independent of everything else. Items 1 to 5 are slice S0 and are built first; §1a is
slice S17 and waits for the Keep only for its backup path.

1. **World export strips the owner.** `world_archive::pack_world_for_export` is the one export funnel: native
   `export_world_native` (Save-As, the transfer folder, replay snapshots, publish) and the web's
   `strip_secret_from_archive` both go through it. It clears `WorldMeta.owner_pubkey` and `WorldMeta.published_to`.
   Ordinary signed-in saving then claims the empty owner (`WorldMeta::claim_owner`) on the importer's next save.
   Handover also reads the owner: the checkpoint import's `validate_metadata` refuses metadata that already names
   one, and its receipt compares it with the successor persona. Export sanitisation stays separate from handover
   metadata and receipt validation and changes neither.
2. **A world archive handed to someone else has its keys and name tables removed from its records.** (Free text a
   player typed and pictures a
   player drew, such as signs, waypoint names, exhibit labels and exhibit images, are theirs and travel as they are;
   §10 says so.) Export does **not** reuse the handover neutralisation: that keeps identities on purpose
   (`handover::live::eligibility::neutralise` turns local seat 0 into the source's npub and leaves npubs as they
   are). Export gives the copy to whoever opens it: where a type already has an encoding for "the local seat", every
   owner becomes local seat 0; where it has none, the claim is removed. No save or wire number moves. Per type:

   | Row | What names someone | What export does |
   |---|---|---|
   | Plot (`plots`) | `PlotOwner::Npub` | every owner becomes `PlotOwner::LocalPlayer(0)` |
   | Vendor (`vendors`) | `VendorOwner::Npub` | every owner becomes `VendorOwner::LocalPlayer(0)` |
   | Tip Jar (`tip_jars`) | `TipJarOwner::Npub` | every owner becomes `TipJarOwner::LocalPlayer(0)` |
   | Auction (`auctions`) | `AuctionOwner::Npub`; a bid is held by seat number | the owner becomes `LocalPlayer(0)`; a standing bid is removed (`high_bidder` `None`, `high_bid` and `held_sats` 0); the lot stays, and a started auction ends with no bid, which returns the lot to the owner |
   | Market Hub (`market_hubs`) | `HubOwner::Npub` | every owner becomes `HubOwner::LocalPlayer(0)` |
   | Pets (`saved_mobs`: Wolf, Nostrich, Companion, Companion2) | `OwnershipData.owner_pubkey`, a key in hex or `local-player-N` | a non-empty owner becomes `local-player-0` (`tameable::local_owner_key(0)`) |
   | Kept steeds (`saved_mobs`: Steed, Steed2, Steed3) | `HorseData.kept_by` (a seat); Steed3's `SteedKeeper::Npub` | `kept_by` `Some(_)` becomes `Some(0)`; `SteedKeeper::Npub` becomes `SteedKeeper::LegacyLocal(0)` |
   | Legacy pets in player rows (`players[].tamed_pets`) | as pets and steeds | as pets and steeds |
   | Construction anchors and Architect Plaques | `BuilderCredit.commissioner_npub` (written today as `local-player-N`) | becomes `local-player-0` |
   | Plan bodies and plaque chains (`PlanData.author_npub`, `DerivationLink.author_npub`) | nothing in production (item 5 pins it), but a loaded save is not bound by that: `plan_store` accepts any body whose marker matches, and `plan::content_hash` covers the author | not rewritten, because a Plan's hash covers the field (B10). Instead export is **refused** when any of these fields is non-empty (the preflight below) |
   | Block authors (`block_authors`), Plot last-seen times (`plot_succession`) | keys and seats | dropped, as built |
   | `WorldMeta.world_override` | an override set's `author_npub`; nothing writes the field in production today | dropped [P] |
   | Place founders, members, pending deeds, welcomes, last names (field 64, from S1) | keys and names | founders set to `None`, the lists emptied (T §11.2); this row is built and tested by S1, not S0 |

   Raid-kill tallies and raid contribution rows are kept: they hold seat numbers, not identities. Joiner records
   (`joiners/`) and the handover folder are never in an archive, which holds only `world_meta.json`, `world.dat`,
   chunks and exhibit images. Free text a player typed (signs, waypoint names, exhibit labels) is not rewritten (§10).

   **Who owns what after import.** Everything the table hands to local seat 0 belongs to seat 0 of whoever imports
   it. On a machine where the importer plays, that is the importer. On a dedicated server no player is a local seat,
   so these claims stay protected from every joiner until the operator acts; S0 adds no tool for that. To a joiner a
   `LocalPlayer` owner is never its own: `HostedServer::validate_block_edit` refuses its break inside the Plot
   (`remote_plot_allows`, `EditRefusal::ForeignPlot`) and its break of the Vendor, Tip Jar, Auction block, Plot
   Marker or Market Bell (`economy_owner_allows`, `EditRefusal::EconomyOwner`). "Local seat 0" is never built as
   "unowned" or as public access: the test `an_imported_export_gives_no_joiner_the_old_owners_claims` imports the
   exported fixture into a real `HostedServer` with a real `RemoteClient` (the joined harness, since `TestHost` does
   not run the edit validator) and checks that a verified joiner's break in the Plot and its breaks of each of those
   five blocks are refused, while the host's seat 0 breaks a block in the same Plot.

   **The Plan author preflight.** Before packing, `pack_world_for_export` walks every `PlanData` and every
   `DerivationLink` the save holds and refuses the export (an `Err` with a plain line the caller shows: "This world
   can't be shared yet: a Plan in it names who drew it.") if any `author_npub` is non-empty. The walk destructures
   `WorldSave` exhaustively, as `WorldSave::sort_unordered_rows` does, so a field added later must say whether it
   holds a Plan, and it visits (a grave's stacks now include index 36, the off-hand, because since 0.2.41 a grave
   holds 37 slots; the walk iterates the whole saved list and never assumes the inventory's length, so a grave saved
   before then, with 36 entries, is walked too): every item stack the save holds (each player row's inventory, armour,
   off-hand, crafting grid and cursor, every container, every grave, vendor stock, auction lot and item frame), each
   `Item::Plan`'s author and chain; the laid blueprints (`face_blueprints`, `FaceAttachment::Blueprint`);
   `latent_prints`; `construction_anchors` (their Plan); and every Architect Plaque's chain (`architect_plaques`).
   `WorldMeta.world_override`, whose designs also carry authors, is dropped by the table before the walk. Every caller
   of the funnel (item 1's list, the web's included) gets the same refusal and writes no file; a caller with no player
   at the screen (a replay snapshot) logs the line. Production never writes an author, so ordinary play never meets
   the refusal; it exists so that a hand-made or future save cannot leak one. The rule stands until a migration that
   moves authors out of the hashed fields exists.

   The test `an_exported_world_names_nobody` (the name is shorthand: it proves that keys and name tables are removed
   from the records, and claims nothing about signs, labels, pictures or buildings, §10) builds a world holding one of
   every row above except the last, whose field does not exist until S1 (S1's
   `an_exported_world_keeps_the_turn_and_drops_the_founder` covers it), each naming a fixed test
   key in its hex and `npub1` forms where the type can hold one, plus `owner_pubkey` and `published_to`; its Plans,
   chains and plaques carry empty authors, as production writes them. It decompresses every member of the archive
   and inspects the decoded records: `world_meta.json` through serde, `world.dat` through the save decoder, and each
   chunk and exhibit member's bytes. It first packs the fixture with `pack_world` and proves each identity marker is
   present, one assertion per row; then packs it with `pack_world_for_export` and proves each marker is gone and each
   row has the export form above. Searching the compressed archive's bytes proves nothing and is not the test.
   A separate test, `an_export_with_a_plan_author_is_refused`, takes the same fixture and, one holder at a time (a
   Plan in a chest, in a player row, in a grave's off-hand slot (index 36), in an old 36-entry grave, a laid
   blueprint, a latent print, a construction anchor, a plaque chain link), sets one `author_npub` to the test key:
   each export is refused with the plain line and writes nothing.
3. **The dormant public skin-publish path is removed.** `/ws publish` (`commands/builtins/workshop.rs`),
   `CommandResult::PublishOverrideSet`, its executor arm and the `beacon_publish` extern are deleted; they are
   unreachable in the shipped web build (the site stubs make them throw) and are the only code that would write a
   player's key into a public post. `tools/smoke/forbidden-symbol.mjs` gains `axenstax_openstash_publish`.
4. **Plan and plaque text is sanitised on display.** The roster sanitiser (`hosted_server::sanitise_handle`) is
   private, native-only and counts characters, while Plan and plaque displays compile for the web too. S0 adds one
   shared, cross-platform function, `display_text::sanitise(text, max_chars, max_bytes)`: control and bidirectional
   characters removed first, then the text cut at a character boundary to both limits. `sanitise_handle` calls it.
   Names use 32 characters and 32 bytes (the wire's cap); Plan and plaque lines 32 characters and 128 bytes [P].
   No display code slices a string by byte index (the plaque's commissioner line does today and can split a
   character).
5. **A test pins that a Plan's author field is empty** on every production constructor. The "Tip" button on a plaque
   is today drawn whenever tips are visible and merely disabled for an empty author; S0 makes it not drawn at all for
   an empty author [P], through one predicate (`tips_visible && !link.author_npub.is_empty()`) that the test calls,
   so the button can never be reached by a mark.

**As built (S0).** The export funnel is still `world_archive::pack_world_for_export`, which now calls one function,
`world_export::scrub_for_export` (new module `world_export.rs`, cross-platform, with `world_export/plan_authors.rs`
for the preflight): the Plan author preflight first (an exhaustive destructure of `WorldSave`, as
`sort_unordered_rows` does; `Err(world_export::PLAN_AUTHOR_REFUSAL)`, exactly the line in item 2), then the scrub of
the table row by row, then `pack_world`. It does not call `handover::live::eligibility::neutralise`, and
`unpack_world_for_import` is unchanged. Tests: `an_exported_world_names_nobody`, `an_export_with_a_plan_author_is_refused`,
`no_production_plan_has_an_author` and `the_tip_button_is_not_drawn_for_a_link_with_no_author` in
`world_export/tests.rs`; `an_imported_export_gives_no_joiner_the_old_owners_claims` and
`an_imported_export_is_claimed_by_its_first_signed_in_save` in `test_integration/export_import.rs` (the joined test
runs a real `HostedServer` and a real `RemoteClient` that signs its join request with the old owner's key, so the
server verifies the identity through the production handshake; it needed `HostedServer::validate_block_edit` visible
to the crate, and judges the five economy blocks in a Creative world, where the Plot gate is out of the way, because
a Plot Marker inside its own Plot is otherwise refused as `ForeignPlot` first; the claim test drives `save::save_world`
with a persona set and fails if `claim_owner` leaves that path). The host's own break in the imported Plot, through
the client game's break arm in Survival, is the GPU-harness test
`game_harness_an_imported_exports_plot_is_the_hosts_to_break` (`#[ignore]`, run locally). Item 3: `/ws publish`, `PublishOverrideSet`, its game-loop arm, `beacon_publish_pending` and
`beacon_publish` are deleted, and `axenstax_openstash_publish` is on the web-bundle list of
`forbidden-symbol.mjs` only (the site's `cloud.js` keeps its throwing stub). Item 4: `display_text::sanitise`
(trimming kept, so `sanitise_handle` behaves as before) with `sanitise_line` for Plan and plaque lines; plan_ui,
vendor_ui and the village bell no longer slice a string by byte index, and every Plan name, author and commissioner
line they and the plaque, the build prompt and the build and tip toasts draw passes through `display_text::sanitise_line`
or `display_text::short_author` (sanitise, then shorten) first. The review's second pass added the rest: the bell's Tip
toast (`short_author`), `Item::name` for a Plan (display only; the stored name and the Plan hash are unchanged), the
derivative checkbox, the build-guide heading and toasts, the plaque-built toast, and the two abbreviated-npub helpers
(`friends_ui::short_npub`, the lobby's server column), which now sanitise and cut by characters. Item 5: `plan_ui::tip_button_drawn` is the
one predicate. Every caller of the funnel shows the line or logs it and writes no file: the native Save-As and
transfer-folder paths show `Export failed: <line>`, the replay snapshot toasts and logs it, the web Backup now
reports its result on the lobby status line (it only logged before), and the web profile export returns the line
and writes no bundle. Corrections to this section: (a) a grave, a player row and the other holders are walked
as item 2 says, but a save holds no crafting grid or cursor (they are runtime-only), so there is nothing to walk
there; the walk also covers furnaces, composters, dispensers, carts, power-device fuel, a construction anchor's
locked materials and both steed packs, which the list did not name; (b) the `workshop-publish` Trial listened for
the event only `/ws publish` fired, so it is retired with the command (its JSON, list rows and hint texts are
removed; the `WorkshopPublish` event variant stays so an old scenario still parses).

### 1a. No storage on servers the player does not own (B27, slice S17)
**Read first, then decide the edits:** where the built world backup ("Keep in your Stash", the Stash client) and
any profile or contacts sync put their data today, and which of those are a player's own machine, a Keep, or a
public server. Then: remove or disable every path that stores on a public server; keep the handshake and sign-in
paths; point the backup at the player's Keep (the built labels already expect "Back up to my Keep"); where no
Keep is set, the switch is absent and the world card says the world lives on this machine only. Nothing already
stored anywhere is fetched or deleted by the game on the player's behalf without their asking. Test:
`nothing_is_stored_on_a_server_the_player_does_not_own` (a list of every outbound write, each classed as
handshake, sign-in, direct to a host, or the player's own Keep).

#### §1a survey (as found, 2026-12-08)
Read-only survey of `game/engine/src` (native and web) and the web page's scripts on `journey-spec` at 7699f946.
Paths are under `game/engine/src` unless named. Classes: HS handshake, SI sign-in, DH direct to a host, OK the
player's own Keep, PS public storage.

**Writes**

| # | Where | What is written | To where | Trigger | Build | Class |
|---|-------|-----------------|----------|---------|-------|-------|
| 1 | `online_join.rs:236` | Sealed join offer, kind 20900 (NIP-44, runtime key, persona attestation inside) | player's "Your relays" | player's Join with a contact or invite | native | HS (ephemeral kind) |
| 2 | `online_host.rs:845` | Sealed join answer, kind 20901 | host's "Your relays" | an offer arriving while the player hosts online | native | HS |
| 3 | `fray_play.rs:47` (fray `decented-net` `rendezvous.rs`) | Room-code offer/answer, kinds 20910/20911 | player's relays (Fray's defaults switched off) | Host Game / Join by room code, Keep join by code | native | HS |
| 4 | `nat/stun.rs:174` | STUN binding request | `stun.l.google.com`, `stun.cloudflare.com` | hosting or joining online | native | HS (nothing rests) |
| 5 | `nat/upnp.rs:123`, `:202` | UPnP port mapping | the player's own router | hosting online | native | HS |
| 6 | `discovery.rs:34` | LAN beacon, UDP 7705 broadcast | this network only | hosting | native | HS |
| 7 | `server_card_publish.rs:44` (`server_main.rs:1330`), retract `:74` (`server_main.rs:1308`) | Server Card, kind 30422 (addressable: name, about, region, endpoint, capacity, privacy), 5-minute heartbeat; NIP-09 kind 5 on turning off | `--card-relays`, else `PUBLIC_DEFAULT_RELAYS` | operator's `--announce` or console `announce` (opt-in, off by default) | dedicated server | HS per the brief, but it rests (see doubts) |
| 8 | `native_signin.rs:236`, `:245`, `:473` (vendored `signet-nip46-client`) | NIP-46 requests, kind 24133, including signing 21236 auth, 31000-bound joins, 30420 player attestation | player's relays / the bunker's relays | player's QR or paste sign-in; restore at start | native | SI (ephemeral) |
| 9 | `persona_gate.rs:313`, `admin/records.rs` | Local challenge 21236 (audience `axenstax-local-signin`) and admin records 27424, signed over the permissions pairing | the signer's relays (24133 only); the records stay in `profile/admin.json`, `grants.json` | sign-in on an administered machine; admin actions | native | SI (records never published) |
| 10 | `server_main.rs:813`, `:859` (`admin_relay.rs:144`) | Operator admin command, kind 27422 | `--admin-relay`, default `PUBLIC_DEFAULT_RELAYS[0]` | operator's `--admin-publish` / `--admin-sign` CLI | dedicated server CLI | SI (ephemeral kind) |
| 11 | `server_identity/pairing.rs:150` | Operator NIP-46 pairing (signs 30420 attestation, 27421 claim locally) | pair relay | operator's `--pair` | dedicated server | SI |
| 12 | `ws_transport.rs:334`, QUIC (`network.rs`, `online_host.rs`), Fray QUIC | Game traffic, chunk push, personal snapshots (`personal_sync.rs`), Plan uploads (`plan_upload_client.rs`), live handover stream | the host's own machine | joining / hosting | native | DH |
| 13 | `handover/live/source/publish.rs:153` (`handover/stored.rs:367`, `:486`), `handover/live/resumer.rs:789`, `:804` | Sealed handover Prepared / Committed certificates: **kind 1099, a regular (stored) event**, NIP-44 to the recipient, up to 24 KiB, no NIP-40 expiry tag; the resumer re-publishes ("copy") a retired one to further relays | the relays in the invitation's root context (the host's "Your relays", public by default) | host's "Hand this world to …" plus the recipient's consent; resumer after a crash | native | **PS** (sealed, small, but rests) |
| 14 | `hosted_server.rs:2477` (`kithmoot_keeper.rs:120`, child `kithmoot-agent`) | World chat bridged to a KithMoot room (messages and room state, written by the Node child) | `AXENSTAX_ROOM_RELAYS` only (no default; trotters refused by `world_room::lint_relays`) | host's `/room join <link>` with the env var set | native host | **PS** if those relays are public (see doubts) |
| 15 | `keep_world.rs`, `keep_pipe.rs` | The world, as the Keep's child process (stdin/stdout, no socket) | the player's own Keep (Ingle) | Keep starts `--keep-world` | native | OK |
| 16 | `relays_ui.rs:173` | WebSocket open only (reachability check, no frame) | each listed relay | opening "Your relays" | native | HS (nothing sent) |
| 17 | `menu.rs:1401` (`world_detail_ui.rs:202`, `save.rs:4164`) | "Keep in your Stash" toggle: writes `WorldMeta.cloud_save` to disk only; hidden while `STASH_UPLOADS = false`, and no uploader exists | this machine | none (entry not drawn) | native | none (dead) |
| 18 | `open_stash.rs:115`-`125`, `game_loop.rs:6991`-`7074`; `tools/sites/game/static/cloud.js:178` | Beacon follow/publish externs (kind 30820 + Blossom, historically) | nothing: `cloud.js` stubs answer "unavailable"; Beacon/Blossom bundles deleted | web only, inert | web | none (dead) |
| 19 | `cloud.js:131`, `texturepacks.js`, `world_store.js:305`, `loading-screen.js` | Same-origin GETs (skin proxy, packs, exhibits, tips); saves in IndexedDB/localStorage | the game site | player actions | web | no write |
| 20 | `plan_name.rs`, `plan_file_game.rs` (Tier 3 S14) | The maker's name on a Plan file, kind 27425, signed over the play pairing | the signer's relays (24133 only); the statement is written into the `.axeplan` file on the player's own disk | "Save to file with my name", with `NameTravels` | native | SI (never published) |
| 21 | `invite.rs` (2026-12 security review) | Nothing is written: the host persona's kind-30420 player attestation of the invite's runtime key is **rebuilt** from the link's `a=` (its times and signature) to check it, and never published or sent | nowhere (the link is the host's own; the event stays in memory) | parsing a pasted or scanned invite link | native | SI (never published) |

No other `["EVENT", …]` frame, `EventBuilder` publish, HTTP POST/PUT or Blossom upload was found in the
built paths. No kind 0, 3, 10002, 1, 1059 or 30078 is ever published by the game.

**Reads of stored data (not writes)**

- `signet_contacts/relay.rs:49` (`sync.rs`, `ack_wait.rs`): reads mySignet's contacts projection, **kind 30078**,
  and its stored ack copy, written by Signet's rail on public relays (Friends column "Connect", "Sync now").
- `server_resolve_native.rs:36`: reads Server Cards 30422 and attestations (My Servers resolve).
- `nostr_release.rs:159`: reads the signed release, kind 30063; `update_check.rs:40` GETs `latest.json`;
  `self_update.rs:197` downloads the AppImage.
- `handover/live/resumer.rs:700`, `:731`: lookup and readback of kind 1099 certificates.
- `mc_import.rs:340`, `:362`: Mojang profile and skin GETs (the username is sent, and the screen says so).
- `my_servers.rs`, `keeps.rs`, `persona_store.rs`, `profile_bundle.rs`, `postcard.rs`: local files only.

**Doubtful**

- Row 7, the Server Card: an operator's addressable event that rests on public relays for as long as
  announce is on. It names a server, not a player, and red line 1 allows it as opt-in self-publication, but it is
  not "nothing rests there". Owner call: keep as handshake, or require it on the operator's own relay.
- Row 13, kind 1099: the sealed certificates are needed for a crash-safe handover, but they are stored events
  with no expiry on public relays (a ciphertext and two pubkeys, the host runtime and the recipient).
- Row 14, KithMoot: what the agent publishes (kinds, whether messages persist) is in the external Node
  package and was not read; relays are whatever the host puts in the env var, which may be public.
- Signet's kind 30078 projection (read): stored on a relay the player does not own, but written by Signet, not
  by the game; B27 says "grant … not stored on a server the player does not own".
- Rows 8 to 11 rely on the signer's relay choice (mySignet may name trotters for the contacts grant, per
  CLAUDE.md); the game only uses the player's list.
- `save::PublishRecord` / `published_to` (lobby badge): no in-game writer was found (`world_archive.rs:31`
  says so); Publish is the console site's path, outside this survey.

**Proposed edits (smallest first)**

1. Remove the dead Stash surface: `STASH_UPLOADS`, the `ToggleStash` action and words, `KEEP_*` strings, and on
   the web the `open_stash` Beacon externs and `cloud.js` stubs; keep `WorldMeta.cloud_save` read and ignored
   (save format unchanged). Where no Keep is set the switch stays absent and the world card says "This world
   lives on this machine only."
2. Kind 1099: add a NIP-40 `expiration` tag at the root's expiry, and when the host has a Keep put the Keep's
   relay first in the root context (or only it). Reclass as handshake once it expires.
3. KithMoot `/room`: require `AXENSTAX_ROOM_RELAYS` to be the host's own Keep relay (refuse any other), or
   remove `/room` until the Keep carries rooms.
4. Server Card: owner call; if B27 applies, default `--card-relays` to the operator's own relay and drop the
   `PUBLIC_DEFAULT_RELAYS` fallback.
5. Point the world backup at the Keep ("Back up to my Keep") only when the Keep pipe gains a backup message;
   until then nothing uploads.
6. Write `nothing_is_stored_on_a_server_the_player_does_not_own`: a source scan that lists every `EVENT`
   frame, `EventBuilder` kind and HTTP method and fails on a kind outside 20000-29999 sent to a relay that is
   not the Keep's, with rows 7, 13 and 14 named until they are settled.

**As built (S17, 2026-12-08)**

- **Removed (rows 17, 18).** The native Stash surface is gone: `save::STASH_UPLOADS`, `CardAction::ToggleStash` and
  its handler, the More menu entry and its `KEEP_*` words, the create dialog's "Save to your Stash" block and its
  `cloud_save` plumbing, the pause menu's Stash toggle, `PAUSE_STASH_TOGGLED` and its handler, and the "Save & Stash"
  labels. `WorldMeta.cloud_save` stays in the format, read and ignored, so an older `world_meta.json` opens
  unchanged. A world's page now shows one line, "This world lives on this computer." ("this device" on Android),
  and promises no backup. The backup switch is **absent** (no Keep backup message exists yet; edit 5 stays open).
  The web's inert Beacon externs (`open_stash.rs`) and their `cloud.js` stubs are **kept, not removed**: the
  Stash page browse and the follow/download paths in `game_loop.rs` and `stash_page_ui.rs` still call them, and
  every stub answers "unavailable", so nothing leaves the page (the offline CSP and `forbidden-symbol.mjs` hold
  this). Removing them is a wider cut of the web Stash page, left for its own change.
- **Kind 1099 expires (row 13).** `handover::crypto::seal_phase` adds a NIP-40 `expiration` tag at the root
  context's expiry, after the recipient's `p`. The readers (`open_candidates`, `stored::Route::matches`, the
  retirement record) go through one rule, `handover::stored_recipient_tag`: the `p`, then either nothing (a
  certificate sealed before S17) or exactly the root's expiration; any other shape names no recipient. Tests:
  `handover_stored_certificate_carries_the_root_expiry`, and the seal test asserts the built event carries it.
  The Keep's relay first in the root context is **not built** (the Keep is not finished).
- **The test.** `test_integration/outbound_write_lint.rs`,
  `nothing_is_stored_on_a_server_the_player_does_not_own`: a source scan of production code that tables every
  `EventBuilder` kind, every relay publish frame `["EVENT", ev]`, every caller of `event_frame`,
  `publish_event`, `publish_readback`, `publish_retired` and `copy_retired`, every KithMoot room post and every
  HTTP client file, each with a class (HANDSHAKE, SIGN-IN, DIRECT-TO-HOST, OWN-KEEP, OPERATOR-ANNOUNCE,
  HOST-ROOM, HANDOVER-SEALED, GUARDIAN-COPY, READ-ONLY). An unknown site or kind fails naming the file and asking for a class; a
  stale row fails; an HTTP write method fails anywhere. The vendored `signet_nip46_client` (SIGN-IN) and
  `decented_net` (HANDSHAKE) are classed whole.
- **OWNER DECISION (2026-12-08): KithMoot `/room` (row 14) stays, opt-in and the host's.** The host attaches a
  room and chooses its relays, so bots may listen or take part and a parent may follow the world's chat through
  KithMoot; the §4.2 mirroring rule and §4.3 owned-agents rule are unchanged. It is an accepted exception to B27
  on one condition: **players are always told.** While a room is attached every player in the world, host and
  joiners, sees that chat may leave the game (built, S17 room notice, protocol 116: a notice on the chat panel and a small
  mark when it is closed, and a system line to everyone on attach and removal and to each joiner on join; world-chat
  spec §4.6). Classed HOST-ROOM. A parent who is not
  the host follows their own child's chat by guardian copy (world-chat spec §3.4), not by a room.
- **GUARDIAN-COPY (built, GC-1, 2026-12-08).** An admin of the child's computer signs a `chat-copy` record
  (kind 27424, `ChatCopy { subject, to, relays }`, `to: None` is off, latest per persona wins, 1 to 3 `wss://`
  relays and never `relay.trotters.cc`; read by `capability::chat_copy`, no copy on an unreadable household).
  While it is on and the seat's chat is on, the child's own client batches the child's own said and heard lines
  (`guardian_copy::Copier`, 20 lines or on leaving the world) and publishes each batch from a worker thread as a
  NIP-17 gift wrap sealed by the install's runtime key to the guardian, with a NIP-40 expiration 30 days out, to the
  record's relays only. The child sees "A grown-up can read your chat, signs and books." on the chat panel while it is on. Sites:
  `guardian_copy.rs` (`private_msg_rumor`, `gift_wrap`, `publish_event`).
- **OWNER CALL (open): Server Card relays (row 7).** The operator's opt-in `--announce` (red line 1) rests an
  addressable 30422 on `--card-relays`, else `PUBLIC_DEFAULT_RELAYS`. Keep it, or require the operator's own
  relay and drop the public fallback. Classed OPERATOR-ANNOUNCE until decided.

## 2. Open Plans: the world keeps the Plan behind every plaque (slices S6a and S6b)

**Revised 2026-11-24 (S6's plan, thirty-two rounds of independent review).** The first draft of this section had
the authority keep bodies in a `plan_store/` folder beside the world, filled by joiners' uploads. Checked against
the code, that could not be built as written: a built Architect Plaque holds no body and no marker, only a chain
of content hashes; two different bodies can share its key; `complete_build` drops the body; and nothing in the
engine takes an item and grants another as one safe step for a joined player. The slice is therefore two, and
the full design is the S6 section of the build plan (`docs/superpowers/plans/2026-11-15-tier3-build-plan.md`),
which this section summarises and which wins where they differ.

**S6a: local seats, no wire change.**
- **What is kept is a washed copy** (`plan_wash::washed`): the same design with no typed text and no person in
  it. Names become two words made from the design's hashes, authors are blank, `authored_in` is "creative" or
  "survival", the licence is the default, `is_master` is false. A shipped Plan keeps its shipped name. Only a
  sound design is kept (each side 1 to 32, every cell in bounds and a known block) and only if its stored form
  is at most 1 MiB.
- **Where it is kept**: in world state, `World::plan_keep`, saved as **`WorldSave` field 65 `plan_keep`**:
  deflated bodies by washed marker, and one binding per plaque cell. Not a folder, and no least-recently-used
  eviction: a body lives exactly as long as a plaque or a build under way refers to it. A joined client's keep
  is off; both worlds of a two-world `--no-lend` host carry theirs asleep (byte for byte, nothing bound or
  retired).
- **Bound where the plaque is installed** (`plan::complete_build`, village generation), by the cell actually
  written; the binding goes when the plaque block goes (`World::set_block`, and a sweep of loaded cells).
- **A world's share of designs is 12 MiB** of deflated bodies, applied where a build begins (a local seat's
  auto-build and a commission's Confirm, before any lock or fee). A build that would pass it is refused with
  "This world is keeping as many different designs as it can. Room comes back when a design has no plaque, no
  build and no place on a shelf."
- **Take a copy** (B2): an Architect Plaque's window gains the button for a **local seat** that is alive, not a
  Spectator and in reach. The source is the plaque, and later the Library; a laid blueprint is not a source. It
  costs 1 Blueprint Paper; it is free in Creative, and free where Wood is free at the plaque's cell [D, E13 in T
  §0: delegated to this spec by the owner, 2026-11-16], asked through `places::copy_is_free`, built on
  `places::class_free_at`. The Work Plaque's button belongs to S9.
- **Plaques that stood before S6a** give a copy only where their row is exactly a shipped Plan's (village
  buildings and shipped designs), bound once on load. A player's own older build has no body to give.
- **The `PlanLicense` field** is kept in the data for layout stability and is no longer shown, chosen or read by
  any rule.
- **A joined seat cannot take a copy until S6b.** Its plaque window says "Copies are taken on the host's own
  screen for now." (Superseded: S6b-1 and S6b-2 below. A Strict seat and the second and later joined seats still see it.)

**As built (S6a, 2026-11-25).** Everything above was built as written, with these differences. The full list is the plan's
"As built (S6a)" (`docs/superpowers/plans/2026-11-15-tier3-build-plan.md`, S6).
- **Save.** `WorldSave` field 65 `plan_keep`, save format 77, no protocol change (105). Spec 02 carries the layout.
- **Checked before it leaves (session decision D9).** The engine never offers, copies, exports or hands over a kept body it
  has not checked, and never writes an identity into the keep itself: every insert goes through `plan_keep::bind`'s
  keepable check, `install_built`'s wash, or `restore` after the wash. The wash runs at every world open, at every archive
  import (`.axeworld`, `.axeprofile`, the web file import), in the handover receiver before it writes and in the
  personal-record write at open: a body that is not an award (a typed title, an author, an oversized or damaged blob) is
  dropped with the bindings that name it. Bytes already at rest in a `world.dat` file stay until the engine's next
  successful save of that world (a file-moving limit; the console moves files byte for byte). Export reads the keep first, refuses a body that names
  an author, then writes every passing body again. A handover packs only washed bodies.
- **What a copy is.** One Blueprint Paper, taken from the first stack of at least one in the order selected slot, rest of
  the bag, off-hand, crafting grid, cursor; nothing in Creative or where Wood is free at the plaque's cell
  (`places::copy_is_free`). The seat must still be looking at the plaque within its reach (5 blocks, 7 with a Reach Claw), and
  needs a free slot. The refusals' words: "That's too far away.", "There's nothing to use there.", "This Plan was not kept
  here.", "Make room for the Plan first", "This changed while you were looking. Look again.", "You need Blueprint
  Paper", "The Plan could not be saved on this computer." and "Copies are not taken while hosting with --no-lend.".
- **The licence is gone from every screen** (the capture picker, the first-time screen, the Inspect line, each chain row);
  `PlanLicense` stays in the data.
- **A build the world has no room for** is refused with "This world is keeping as many different designs as it can. Room comes back
  when a design has no plaque, no build and no place on a shelf.", and a design whose history passed 1 MiB with "This design's history is
  too long to keep, so it cannot be built.".

**S6b: the wire (its own evidence pass and plan review before any code).** One exchange carrier that takes
items and grants or starts something in return as a single step, alike in both inventory modes and safe across
a disconnect, a death and a save; on it, a joined seat's copy (`ItemAction::PlanCopy`, the body on
`PacketType::PlanBody = 81`, in chunks up to S6a's 1 MiB bound), a joiner's uploads with their limits and
strikes, and a joiner's auto-build (`ItemAction::PlanBuild`), which removes the refusal
`JOINED_AUTO_BUILD_TOAST`. The limits the first draft gave for uploads (chunk size, in-flight and daily counts,
strikes) are S6b's to set afresh, per attempt and not only per completed body.

**As built (S6b-1, 2026-12-04, branch `tier3-s6b1`, protocol 111).** S6b was split: S6b-1 is a joined seat's copy;
uploads, a joiner's auto-build and marked joined copies are S6b-2. The "exchange carrier first" order is superseded
(owner, 2026-12-03): a joined copy needs no new carrier, because the take is one numbered window event (a `Take` of
the paper, a `Take` of 0 when free or believed) followed by the Plan's grant at the next event. Spec 04 §4.2j has
the wire; Spec 05 §16.13 the window.
- **Who.** A joined seat 0 in the Mirror inventory mode. A Strict seat cannot (owner call O1, default kept: a staged
  take and grant is about a day more). Not the web build, which joins nothing.
- **What.** The canonical unmarked copy (`plan_copy::canonical_copy`): the kept washed body with its lineage rebuilt
  from its own design hash (decision O8, session 2026-12-03). It carries no maker's mark and no ancestor credit;
  marked joined copies are a later slice. The price is the host's (`places::copy_is_free` at the plaque, on the host).
- **The refused list** is the current host's own `refused-marks.txt`, read when a read is prepared, each tick while
  it streams and at the take. It does not follow a handover: a promoted world reads its recipient's own list (O6,
  default kept; carrying it is a new handover member kind).
- **Nothing durable for a read** (O3). The body is held in memory and checked there; it is written to the player's
  Plan store only just before the take is sent. An accepted copy marks its file held; a body file a refused or
  abandoned take wrote is removed, under the store's lock, only if no accepted copy in any copy of the game marked
  it held.
- **The folio** gains an unmarked entry for an accepted joined copy, only under the press's sign-in (O2).
- **Limits** are in §10.

**As built (S6b-2, 2026-12-07, branch `tier3-s6b2`, protocol 114).** A signed-in joined Mirror seat uploads a Plan
body in file form (packet 86) and auto-builds it in the host's world (`ItemAction::PlanBuild`); a joined capture can
credit its maker on the host; a joined copy of a plaque whose mark row the host vouches for is a **marked** copy
(packet 81 `MarkedHead`). Spec 04 §4.2k has the wire, Spec 05 §16.13 the play, Spec 08 §9.0.4 the security.
- **Mirror-only (mode parity, as built).** Copies (S6b-1, owner call O1), auto-build and capture credit are all
  Mirror-only. A Strict seat's upload head is `NotNow`, its typed `PlanBuild` is refused `NotHere` (a world fact; the
  seat stays, and the panel says "Auto build isn't open to this seat here. Use Guided."), its capture is never
  credited, and it keeps Guided build-along. Acceptance: `a_strict_seat_cannot_auto_build`,
  `the_refused_panel_still_offers_guided` (GPU) and `a_strict_capture_is_never_credited`. The plan's
  `a_strict_upload_head_is_not_now` was not written as a test of that name (the head's Strict arm is in
  `plan_upload_serve.rs`'s NotNow check).
- **What travels.** No typed text and no new title-derived field (the host refuses a body that is not its own file
  form); the mark key, signature and vouched ancestors when the Plan is marked. The starter and the credited maker
  are the connection's verified key, never a field of the body. Strikes, counts and tokens are memory only.
- **No Stop** for any ordinary auto-build, local or joined (O-B14). The unused lock spills at the anchor on
  completion; an unpicked spill is gone when the world closes (O-B21).
- **Household limits** `PlansIn` / `PlansOut` are read at the same arms as before (file open, `/import`, Save to
  file), unchanged. A marked joined copy is a Plan in the bag like any other, so `PlansOut` off refuses its Save to
  file by the same check; the plan's dedicated test for that case was not written.

## 3. The maker's mark and where names live (B4, B5, B6, B10)

### 3.1 In the world: names
- `World.plan_makers: BTreeMap<DesignHash, AuthorKey>`: the design hash (§3.2) of a Plan first captured in this
  world, and who captured it. Written by the authority at capture (`plan_mint`). (Field numbers in this spec are merge positions: S6a's `plan_keep` took 65, so the numbers here moved up by one on 2026-11-24; a slice that lands earlier than planned takes the next free number.) Saved as **`WorldSave` field 66
  (as built; the 68 first written here moved, see "As built (S11)"), `plan_makers`**; names players, so **world export drops it**.
- The plaque and the Plan's inspect window show "Drawn here by <roster name>" when the hash is in the table and
  the viewer is in this world. `PlanData.author_npub` and every `DerivationLink.author_npub` stay empty, always.

### 3.2 Leaving the world: the mark
- **The design hash.** `plan::design_hash(plan) = SHA-256("AxeNStax/plan-design/v1" || version || width || depth ||
  height || cells)`: the blocks and the size, and nothing a person typed. (The built `content_hash` also covers the
  name, the author field and the licence, so it cannot be used here.) **Amended for S11 (plan rev 4, T1/T2):** a
  mark is found by its **mark key**, never by the body: two identical bodies share a design hash, and developing a
  Plan changes its body. The Plan item and the plaque row carry `mark: Option<MarkKey>`; `plan_marks` is keyed by
  mark key, and each row holds its own signed design hash.
- When a Plan is captured, the **maker's client** makes a fresh secp256k1 key pair for that one Plan. The **mark** is
  `{ pubkey: [u8;32], sig: [u8;64] }`, a BIP-340 signature by that key over
  `SHA-256("AxeNStax/plan-mark/v1" || design_hash)`. The secret half is written to
  `profile/personas/<npub>/plan_marks.json` (0600), keyed by mark key, and never leaves the device. **Amended for
  S11:** a capture made **signed out** still gets a fresh mark (the credit travels), but its secret is **not kept**:
  signed-out seats share one device and cannot be told apart later, so only a persona can claim a mark (§3.4) or
  keep a folio.
- The public mark is sent with the mint and kept in `World.plan_marks: BTreeMap<MarkKey, MarkRow>` (a `WorldSave`
  field numbered at S11's merge; no identity in it; kept by export). A Plan captured before this slice, or on a build with no key
  support, has no mark and travels unmarked.
- A mark is shown as **two words** from fixed lists (the Feast-name scheme, indexed by the mark's first bytes), for
  example "Amber Heron": "Made by the hand of Amber Heron." Never as hex.
- **Lineage**: a Plan saved as a derivative keeps its parents' marks alongside, in the same order as its derivation
  chain, so "after a design by Amber Heron" survives washing. **Amended for S11:** each ancestor is carried as a
  (design hash, mark) pair, so its mark can be verified with no copy of its body.

### 3.3 The Plan file
`.axeplan`: `magic "AXPL" | version u8 = 1 | PlanData (bincode) | mark: Option<Mark> | ancestors: Vec<Option<(DesignHash, Mark)>>`.
**Amended for S11 (T1, T3, T4):** `PlanData` gains a version that carries the mark key (a version-aware decode reads
older bytes as unmarked), so its layout is not unchanged; this is a save layout revision and a protocol bump at
S11's merge. A file open and a folio draw go through **one admission path**, which rebuilds every derivation link's
`plan_hash` as `SHA-256("AxeNStax/plan-file-link/v1" || design hash)` wherever that link's design hash is known: the
ancestor's where its (design hash, mark) pair is carried, and the Plan's own for its own (last) link. Only an earlier
link with no carried pair uses the child's design hash and the link index instead. So a parent and its derivative
admitted into one world name the parent by one hash, and a build of the derivative counts towards the parent's own
count there; build counts stay distinct per design and no hash can confirm a guessed private title. `plan_wash::is_sound` must hold before a body is stored, shown or paid for.
**Every text field is blanked on write**: `PlanData.name`, each `DerivationLink.plan_name`, every `author_npub`, and
`authored_in`; `captured_at` is zeroed. So the file holds blocks, sizes, hashes and marks, and no word anyone typed.
(The blanked copy has a different built `content_hash` from the named original; that is expected, and is why the
mark and the maker table use the design hash.) Maximum file size 512 KiB. Reading uses the bounded decoder, blanks
the same fields again on read (a hand-edited file cannot smuggle text in), verifies every present mark against the
recomputed design hash, and drops (never refuses on) a mark that fails.

- **Save to file**: on a Plan's inspect window, native only (`rfd`). The file carries no name, no key and no world.
- **Open a Plan file**: at a Drafting Table, native only. Costs 1 Blueprint Paper. While joined, the body is
  uploaded (§2) and the host's policy (§3.6) decides whether it is accepted.
- **The folio**: every Plan a player has held is remembered on their own device (`plan_store` already keeps
  bodies; a `folio.json` index of hash, generated name and mark is added). In any world, a Drafting Table offers
  "Draw from your folio" for 1 Blueprint Paper. This is how ideas cross a railway while inventories do not.
- The web taster has no key library and no file dialog; it neither makes nor reads marks or `.axeplan` files.

### 3.4 Claiming (later, with B5)
A maker can prove a Plan is theirs to one person without telling anyone else: the holder of the secret signs a
challenge. v1 ships the proof for use **inside one world** ("Show this is mine" at a plaque: the client signs the
host's nonce with the mark's secret; the plaque then shows "<roster name> holds this mark" to people in that world,
recorded in `plan_makers`). Attaching a persona name to a Plan file that travels needs the maker's
`NameTravels` grant (§7.5) and is its own slice (S14).

**As built (S14, 2026-12-09; decision 09 option B, owner: "go with your recommendation").**
- **The name is a statement the maker signs as themselves**: a Nostr event of kind **27425** (`plan_name.rs`,
  never published), content empty, tags `t = axenstax-plan-name`, `design = <design hash hex>`,
  `mark = <mark key hex>`, `proof = <128 hex>`, signed by the persona through the **play pairing**, whose allow list gains 27425
  (`native_signer::play_scope`). No display name is carried: a reader is shown the signer's persona as **their own
  book's pet name** for it, else a short npub (never hex), so no typed text crosses (§3.5).
- **The proof binds the persona to the maker** (review blocker): `proof` is a BIP-340 signature by the **mark's own
  secret** over `SHA-256("AxeNStax/plan-name/v1" || mark key || design hash || persona key)`
  (`plan_mark::name_message`, `sign_name`, `verify_name`). Without it anyone holding a copy could sign their own
  persona's statement over the public design and mark outside the game. The statement must carry exactly these
  four tags, once each, and nothing else (review major: no extra tag carries text).
- **The file**: `.axeplan` **version 2** is version 1's `Incoming` followed by `Option<String>` (the statement's
  JSON, at most 2,048 bytes): `magic | 2 | Incoming | Option<String>`. `plan_file::decode` reads versions 1 and 2
  and drops the name; `decode_named` keeps it; any other version is refused as before. The body is version 1's,
  byte for byte, so the design and mark are unchanged.
- **Who may sign**: "Save to file with my name" on the inspect window (seat 0, not joined, native, not Android) is
  shown only for a marked Plan whose mark secret the seat's persona keeps (`plan_claim::secret_kept`: the maker).
  At the press: the file limit (PlansOut), the household's `NameTravels` grant for that persona (off for everyone
  until an admin grants it), the mark the file's own admission checks, and a signer restored as that persona; the
  phone has 120 s. The answer is checked again (it must name this design and mark, signed by that persona, the
  request must still hold, and `NameTravels` is asked again) before the picker opens with the named file, and the
  picker's write asks `NameTravels` once more under the household writers' lock (`plan_file_action::named_gate`).
- **What a reader checks** (`plan_name::named_by`, at a Drafting Table's file open): the event's id and signature,
  the kind, the four tags and nothing else, that its design and mark are the ones admission recomputes and
  verifies, and that the proof is the mark's signature naming this signer. Anything else
  is dropped, never refused on: the Plan opens unnamed. A good name adds "Drawn by <name>." to "Opened from a Plan
  file.".
- **Re-pair**: a play session paired before S14 records the old list (21236, 30420); the vendored client refuses a
  saved session whose list differs from the one it is restored with, so such a session is restored **with its own
  old list** (`play_scope_for`, `play_scope_before_names`): nobody is signed out by the upgrade, and it cannot sign
  a name ("If you paired your phone before names could travel, sign out and pair again."). A new pairing asks the
  signer for all three kinds.
- **Not built**: the name staying with the Plan once held (it is shown at the open; the Plan held carries its mark
  as before, so another person's save of it writes no name), names in the folio, on plaques, or on a joined upload,
  and public claiming of past marks. No protocol or save change (protocol 117, save 87).
- **Known limits**: a named file copied unchanged keeps its name (it names the maker, which is true); the household
  grant behind a name is not carried in the file (a reader trusts the maker's mark, not the maker's household); a
  build before S14 refuses a version-2 file.

### 3.5 Text that crosses
A Plan file has no name in it (§3.3). A Plan read from a file, or drawn from a folio, is shown by a **generated
name** (two words from its design hash). The holder may name their own copy; that name lives in this world and is
blanked again if the Plan is saved to a file. Inside one world a Plan keeps the name its maker gave it, as today, with one exception since S6a: a copy taken from a plaque is washed too (§2), so it carries the generated name and no author.
So a Plan cannot carry a written message between worlds, and the comms ceiling is not bypassed by Plan names. (A design can still draw a
symbol in blocks; that is what §3.6 is for.)

### 3.6 What a host can refuse
- `<world dir>/refused-marks.txt` and the hosting panel: a Plan or any descendant of a Plan bearing a listed mark
  is refused on upload, and standing copies' plaques stop offering copies. Marks are listed by their two words or
  hex.
- Operator policy `plans_from_outside: host | members | anyone`, default **`anyone` on a home host** (its joiners
  are already the host's contacts) and **`host` on a dedicated server**. Both are the host's choice about their own
  world, never the maker's (the exception to B2).
- Removing a build is the ordinary block edit under the world's ordinary rules. **Amended for S11:** a Commons still
  protects its authors' blocks from everyone, the host included; a host who wants a refused build gone inside a
  Commons removes the Commons Stone first, as today.

### 3.7 Who can link a mark to a person (stated plainly)
A mark by itself links to nothing: it is a fresh key used once. These can still link a Plan to a person:
1. **The world it was drawn in.** That world's host holds `plan_makers`, and people in that world saw the name on
   the plaque. Washing protects the maker from strangers, not from their own community.
2. **Whoever handed the file over.** If a friend sends a file, the receiver knows who sent it.
3. **The maker, by claiming it.**
4. **Style.** Lineage ties a derivative to its parent design, and a maker's builds may be recognisable.
Two different Plans by one maker are not linked by their marks. Nothing here is a claim of anonymity against a
determined observer, and no player-facing or site copy may say "anonymous" or "untraceable"; the wording is "your
name stays in your world".

### 3.8 Firsts
"First" is a fact about one world: `plan_makers` records who first drew a design there, for good. Across worlds
there is no clock anyone can trust (B6), so there is no global first; the mark is what a design carries as its
maker's credit, and build counts (`plan_builds`) stay per world.

**As built (S11, 2026-11-29).** S11 built the whole of §3 for **local seats**; joined players are S6b's (see "Not built"
below). It is on branch `tier3-s11`, was reviewed once by an independent reader (0 blockers) and fixed. The plan's "S11"
section (`docs/superpowers/plans/2026-11-15-tier3-build-plan.md`) holds the decisions (D1 to D15) and the round 3 answers
(T1 to T11) these notes refer to. Where this part and the text above differ, this part wins.

*Wire and save.* One protocol bump, **108**, and one save layout revision, **14**, for the whole slice (nothing shipped
between them). Two new `WorldSave` fields, **66 `plan_makers`** and **67 `plan_marks`** (the numbers are merge positions;
§3.1 first guessed 68), so `WORLD_SAVE_FIELD_COUNT` is 67, `SAVE_FORMAT_VERSION` is 81 and `FOOTER_FIELD_COUNTS` has the row
`(81, [67])`. Each table is one bincode blob (`plan_tables::SavedTable`), so the bounded handover decoder charges it once,
not per row. A world that keeps its Plans (`KeepRole::Keeps`) reads and writes both; an asleep one saves the blobs back byte
for byte; a joined client holds none. Both enter `sim_digest` and the Keep checkpoint. Neither field ever goes on the wire.
Spec 02 and Spec 04 carry the layout and the v108 line.

**The mark key on the item and on the plaque row (T1, T2).** `PlanData` (`plan_codec.rs`, hand-written serde) gains a
trailing `mark: Option<MarkKey>` that is encoded and decoded only from `PlanData.version` 2 (`MARKED_PLAN_VERSION`); a
version 1 Plan encodes byte for byte as before, so every old bag, chest, grave, window sync, `plan_store` key, keep binding
and save reads as unmarked. An `ArchitectPlaqueData` row has no version byte and the save reader compares re-encoded bytes,
so the key rides the old `builder_credit` option tag: 0 none, 1 credit, 2 mark, 3 credit then mark, anything above 3
refused. **Every new capture writes version 2, marked or not** (a capture past the table cap, a joined capture and a web
capture are version 2 with no mark), so a design hash depends on the cells and the era, never on whether the seat was signed
in. Also version 2: the Workshop capture and `/import`'s new Plan (`mark: None`). The Satoshi starter hut stays version 1
(`PlanData::built_in_from_cells`: a built-in, not a capture). `plan::design_hash` is unchanged. Developing a Plan keeps
its mark key; Save As is a new capture with its own fresh mark. Admission refuses a Plan of a version above 2 as an
unreadable file.

**Marks.** `plan_mark.rs`. A mark is signed, as §3.2 says, over `SHA-256("AxeNStax/plan-mark/v1" || design hash)`. Its two
words are the Feast lists indexed by key bytes 0 and 1 (`feast::two_words`, 16 x 16 = 256 pairs, so 8 bits show). Hex
appears on no text surface. A signed-in persona's secrets are in `profile/personas/<npub hex>/plan_marks.json`: written
atomically, 0600, oldest row dropped past 8,192, read bounded at 2 MiB before parsing, and a row whose secret does not make
its key is dropped on read. A signed-out or Install capture gets a mark and no kept secret. **A secrets file that is there
but not understood (not a marks file, another version, past the bound) is left exactly as it is** (review M1): the capture
goes ahead and its mark is simply not claimable later. The same rule holds for a file that cannot be read. Only seat 0 is
ever signed in (the signed-in persona is process-wide), so every other split-screen seat captures signed out.

**World tables (D2, D3, T2, T7, T9).** `plan_tables.rs`. `plan_makers: DesignHash -> MakerRow { drew, holds }`: `drew` is
set once by the first capture in the world and never overwritten; it is `Key(Npub(<bech32 npub>))` when the capturing seat
is signed in and **`Anonymous` otherwise** (never a seat key; the single-player "records the local seat" line in §10 is
corrected below); `holds` binds each proven claim to the one mark it proved. `plan_marks: MarkKey -> MarkRow { design_hash,
sig, ancestors }` with ancestors as (design hash, mark) pairs in chain order, at most 32 (the oldest dropped). Save As
appends the parent's own pair; where this world holds no row for the parent's mark, one empty slot per earlier generation
stands in. Both tables together are capped at 2 MiB: a capture checks the cap before it commits, and past it the Plan is
captured with no mark and no row, and the world still reopens. **Export** drops `plan_makers`, verifies every mark against
its design hash and drops a bad one (a bad ancestor becomes an empty slot). **Import** clears incoming maker rows and
verifies the same way. **Handover** (`neutralise`) turns a seat `drew` into `Anonymous`, drops a seat's `holds` and keeps
persona keys; the checkpoint refuses a copy whose maker table still names a seat. A joined or asleep world marks nothing,
because a mark without its row could not be checked.

**Names (§3.1, D2).** The plaque window and the Plan's inspect window show, for the mark that item or plaque carries: "Made
by the hand of <two words>"; "Drawn here by <name>" from the design's `drew` (only for a `Key`, so a signed-out first
capture shows no such line, and the word "anonymous" is never shown); and "<name> holds this mark" for that one mark. **No
name is saved.** The name is worked out at each draw: a persona key shows its roster name now (sanitised), else "someone
who played here"; a seat key shows "player <n> on this computer", counted from 1, never whoever sits at that seat now. To
the persona who drew it the line reads "Drawn here by you", and to the persona who proved the mark it reads "You hold this
mark". A line by design hash also shows on an unmarked item of a drawn design (for example a washed plaque copy); the
holder line is for the mark carried only. Standalone play has no roster, so another person's name appears only when the
world is hosted. A joined client sees no lines (S6b).

**Show this is mine (§3.4, D7).** `plan_claim.rs`, in three halves so S6b can put a wire between them: `challenge` (the
authority; a keeping world only; a fresh 32-byte nonce; a random 32-byte world session id made at the first challenge and
not saved; at most 16 open, the oldest dropped), `sign` (the seat; its persona must be the claimant and keep the mark's
secret) and `accept` (the authority; the challenge is taken by nonce and used up whatever happens; the claimant must match;
the signature is checked against the record the authority kept, never against what the reply says; the T9 cap is
checked first). The signed message is `SHA-256("AxeNStax/plan-claim/v1" || nonce || mark key || design hash || world
session id || claimant key)`. On success `holds[mark]` is the claimant's key and `drew` is untouched. The button is offered
only to a seat signed in as a persona that keeps the secret and does not hold the mark yet, in a world that keeps the
tables. A claim needs no `plan_marks` row: it lands under the design hash of the body held (the item in the slot; for a
plaque, its mark's row, else the kept body). "Name your copy" is in the inspect window for seat 0: only `PlanData.name`
changes (the mark key and design hash do not cover it), up to 64 characters, and it is blanked on file write.

**The Plan file (§3.3, D6, T3 to T5, T8).** `plan_file.rs`, native only. `"AXPL" | 1 | bincode(Incoming { plan, mark,
ancestors })`, at most 512 KiB (`MAX_FILE_BYTES`), extension `axeplan`.
- *Write* (`encode`): the file form blanks the name, every link's name, every author and `authored_in`, zeroes
  every `captured_at`, resets the licence, clears Master, **keeps the develop state** (not text) and rebuilds every link's
  `plan_hash` from design hashes. The mark and ancestors come only from the `plan_marks` row of the item's mark key, and only
  when that row signed this body's design hash and every pair checks. Otherwise the file is unmarked. An unsound body, or a
  joined stand-in, is not written. The write is atomic and syncs the folder.
- *Link hashes:* `SHA-256("AxeNStax/plan-file-link/v1" || design hash)` for every link whose design hash is known, **the
  Plan's own link included**, so a parent and a derivative admitted into one world name the parent by one hash and a build
  of the derivative counts towards the parent's own count; an earlier link with no carried pair takes `SHA-256(domain ||
  child design hash || index as u32 LE)`. Carried pairs line up with the links at the end of the chain.
- *Read:* the declared length over 512 KiB is refused unread, and the stream read stops at 512 KiB + 1; the decoder
  refuses bad lengths and trailing bytes, and more than 32 ancestors before reading them; text is blanked again.
- *The one admission path* (`admit`, pure, changes no world): blank again and clear the body's own mark key (only the
  file's `Mark` is believed); refuse a version above 2; `plan_wash::is_sound` before anything else is done with the body;
  keep the mark only if the body is version 2 and its signature verifies against the recomputed design hash, and check each
  ancestor the same way (a failing mark is **dropped, never refused on**); rebuild the chain; wash (generated name, two-word
  link names, not a Master, Developed). A file open and a folio draw both go through it. `record` then inserts the mark's
  row when the Plan is held, within the cap and only in a world that keeps the tables, never a maker row (a Plan that only
  arrived has no drawer here), and remembers the body.
- *Develop state:* a **Latent Plan saved to a file opens Latent** (review m5): the file route restores the carried state
  after admission. A folio draw or a plaque copy arrives Developed, as a washed copy always did.
- *The web:* none of this compiles for the web build (below).
- *`/import` (T10):* a schematic past the Plan bounds (axis 32), whose index count differs from its declared volume, or
  that decodes to nothing but air, is refused before the body is allocated. The compressed file is read only up to 1 MiB
  (size, then the stream) and the decompressed data up to 16 MiB (it was 256 MiB).

**Bring Plans in, send Plans out (D10).** The two S10 limits stay independent. "Bring Plans in" (`Limit::PlansIn`) gates
every file route in: a file open and the `/import` command, which asks **before it reads** (`importschem::import_at`,
seam `plan_file_action::plans_in_at`; seat 0 asks the persona signed in, any other seat the machine-wide limits). It never
gates a folio draw or a plaque copy. "Send Plans out" (`Limit::PlansOut`) gates the write of a Plan file and nothing else.
The picker's request carries the seat, the world visit (a new visit starts at every world change and at leaving a world)
and the persona that asked. The worker asks again under the household writers' lock immediately before any I/O, with the
lock held during the I/O (no lock means "That couldn't be checked just now, so nothing was done.", and nothing happens);
the answer is asked once more when the opened bytes reach the game. So a stale or denied export creates or overwrites
nothing, and a stale open takes nothing.

**The folio (D8).** `folio.rs`, native only. `profile/personas/<npub hex>/folio.json`, written atomically 0600; a signed-out
seat keeps none. Each entry holds the design hash, the body marker (to find the body in `plan_store`), the generated name
(recomputed on read, so a hand-edited name is not believed) and the mark and its ancestors. One entry per (design hash,
mark key), the newest replacing; at most 1,024 (the oldest dropped); read bound 12 MiB (size, then the stream). Marks are not
verified when the folio is read; admission verifies them at the draw. A folio that is there but not understood is left as it
is and nothing is recorded into it (review M1). An entry is recorded for the seat that acquired the Plan: its own capture
(both capture sites), a file it opened, a Plan picked up through the client's pickup pass ("gift"; the Satoshi starter hut is
not recorded) and a plaque copy (the entry carries the plaque row's mark set, and the copy's item carries that mark key when
the row signed this body's design, T1).

**The Drafting Table window (D9).** `drafting_ui.rs`, `plan_file_game.rs`, `drafting.rs`. Right-clicking a Drafting Table
on a native, not-joined game opens the window for **seat 0 only**: its buttons take seat 0's pointer. Another local seat keeps
the old Builder commission or toast. It offers "Open a Plan file" (not on Android, which has no picker), "Draw from your
folio" (a "Draw" button per entry, listed by generated name and the mark's two words; a signed-out seat is told to sign in)
and, when a Builder has claimed the table, "Commission a build" as well. None of the table's own actions needs a Builder.
**There is no controller press for Draw.** The window is in every modal set, and it **closes** when its seat dies, walks out
of the reach a container window uses (`container_window::container_in_reach`) or the table is gone. A draw or an open takes
1 Blueprint Paper (none in Creative), through the paper and bag steps S6a built for a plaque copy. Every check comes before
anything changes: the seat may act, `plans_from_outside` and the refused marks (below), room in the bag, the paper, the body
stored. Only then is the paper taken and the Plan put in the bag and its folio entry written; a failure takes no paper and
adds no entry. An opened file's reach to the table is checked again when the bytes arrive, before the paper is taken ("You're
not at the Drafting Table now, so nothing was done."); a folio draw does not re-check reach at the press (the window has
already closed if the seat left reach). "Save to file" is a button in the inspect window, for seat 0 on a native game that is
not joined.

**plans_from_outside (D11).** `plans_from_outside.rs`. `host | members | anyone`, a runtime policy of the host and never
world state: default **`anyone` on a home host**, **`host` on a dedicated server and on a Keep**. A home host sets it on the
hosting panel; the dedicated server and the Keep read **`--plans-from-outside <word>`**, else the environment variable
**`AXENSTAX_PLANS_FROM_OUTSIDE`**; the flag wins; a word that is none of the three, or a flag with no value, refuses to start
(the `=` form is not read, so write the value as a second word). `host` is the hosting machine's local seat 0. `members` is
the host, every local seat on the computer, and the host's contacts at Kin or Kith (`online_admission::admits_play`; a Ken
contact is not a member). `anyone` is everyone who can play. It governs **admission only**, a file open and a folio draw. It
**never gates export** and never a plaque copy (that Plan is already in the world). Today it can only be seen at work on the
host's own seats, which every policy admits; it bites for S6b's joiners, who arrive with a contact tier. Since the 2026-12
security review it is read for a joiner's **auto-build** (`plan_build::judge_build`, at admission and again at the press): a
joined seat is never the host or a local seat, its contact tier is its tier in the host's book (seat 0's; none on a dedicated
server), and a design this world keeps behind a plaque (`plan_keep`, by design hash) is not from outside, so a copy taken here
always builds. Refused as `UploadRefusal::RefusedMark` ("This world doesn't take that Plan."), no new wire code. A drawing
left in a Library (`Leave`, `shelf_leave::ask_for_proof`) is a Plan from outside too and is judged the same way (owner
decision, 2026-12), so on a dedicated server's default (`host`) joiners leave nothing on its shelves. On a server with no
host seat (a dedicated server) the refusal carries the existing `detail` byte `plan_upload_wire::OUTSIDE_CLOSED` (1), and
the joiner is told "The person who runs this server hasn't opened it to Plans from outside." (the final security review,
L8; `UploadRefusal::words_with`); an older client reads the detail as nothing and shows the plain words. No wire change.

**refused-marks.txt (D12, T6).** `refused_marks.rs`, in the world's folder (`<worlds>/<world>/refused-marks.txt`). One mark a
line, as its **two words** (any case and spacing; only a pair a mark can show counts) or its **64 hex characters**; blank
lines and lines starting `#` are skipped, and any other line refuses nothing and is warned about by number, never by text.
Two words refuse **every** mark that shows those words (about one in 256 of all marks, other makers' included); hex refuses
one. A Plan is refused when its own mark or **any ancestor mark it carries** is listed. The file is read again at the action
and the answer is that moment's: the plaque copy (`take_plaque_copy`, read at the press as well as when the window draws the
offer), a file open and a folio draw (before room, paper or the store, so a refusal takes nothing). A plaque is checked
through its row's key and the ancestors in that key's `plan_marks` row, so a parent that never reached this world still
refuses. The read is bounded at 64 KiB (size, then the stream); a file past the bound or not text keeps the **last good list**
of that world, and another world starts empty. **If the first read of a world finds the file past its bound or unreadable
there is no list to keep, so nothing is refused; the hosting panel says so** ("Your refused marks file couldn't be read, so no
marks are refused.", review m1). The host adds a line from the hosting panel's entry box (two words or hex) or the plaque
window's "Refuse this mark" (seat 0, not joined, a marked plaque not already refused; it writes the mark's hex). `add` keeps
the host's own lines and comments, never writes over a file that cannot be read or is past its bound, and writes through
the writer the other world files use (the handover save fence, then the folder synced; an existing file keeps its mode, a
new one takes the default). **T6's limits are stated on the panel in plain words:** a refusal holds only for the ancestry a
Plan carries, a maker can strip it, and a Plan with no mark is never refused; and two words refuse broadly. S11 wires no
reader on a dedicated server: the file is read by the game on the hosting machine, and the server's own uploads are S6b's.

**The hosting panel.** `hosting_panel.rs`: the "Plans from outside" choice (host: "Only me"; members: "My Kin and Kith, and
this computer"; anyone: "Anyone playing here"), and the "Refused marks" list, entry box, the unread notice and the two plain
notes. Both host panels (`lan_ui`) draw them, with or without the world view.

**The web build carries none of it (D13, T8).** The types (`MarkKey`, `Mark`, the plaque row, the tables) compile on every
target, but nothing on the web signs, verifies, reads a file, keeps a folio or runs the gate: `plan_file`, `plan_file_action`,
`folio`, `drafting`, `drafting_ui`, `refused_marks`, `plans_from_outside` and the signing and claim code in `plan_mark` are
native only, and the two domain strings are native only. A web world import or export drops every mark (`scrub_marks`: it
cannot verify), so a native world that passes through the web loses its marks. A web capture is version 2 and unmarked.
`tools/smoke/forbidden-symbol.mjs` lists eleven markers (the three domains, `plan_marks.json`, `folio.json`,
`refused-marks.txt`, `axeplan`, "Draw from your folio", "Open a Plan file", "Refuse this mark", `plans-from-outside`), and
`the_web_build_contains_no_plan_file_or_gate_code` pins both the rows and the native gating of each defining module.
Android makes marks but has no file action (no picker).

**Corrections to the text above.** (a) §3.1's "field 68" is field **66**. (b) §3.3's "Open a Plan file ... While joined, the
body is uploaded" and §3.6's "refused on upload" are S6b's; S11 refuses at a file open, a folio draw and a plaque copy.
(c) §10's "its world records the local seat as maker" is `Anonymous`, shown as no line. (d) §3.6's "standing copies' plaques
stop offering copies" is built: the plaque's offer becomes the line "The host of this world has refused this Plan's mark."

**As built (S12d, joiners ride out, protocol 118).** A joiner J in host A's world may ride A's line on to the
persona B it names, when B is J's own Kin or Kith contact.

- *How J learns the destination without A naming it.* Packet 83 carries, per connection, a random 32-byte
  `GateStatePacket.salt` (new with the slot, the same in every packet of a connection), and each view of an honoured line
  carries `ArchView.dest_tag = SHA-256("axenstax-gate-tag-v1" || salt || destination persona)` (`gates_wire::dest_tag`).
  J's client tests the tag against the Kin and Kith rows of its own book only (`gates_wire::match_tag`,
  `gate_travel::joiner_departure`), so it never shows a persona it did not already hold. **Known limit, stated plainly:**
  the tag is a commitment, not a secret. Anyone who receives it can test any persona they can guess (a dictionary of
  npubs seen elsewhere, such as a relay's), so a joiner can learn "this line runs to X" for any X it already suspects.
  It cannot read a name it has no guess for, and the salt stops tags being compared across connections.
- *The lamp.* A joined client draws a lamp told `Lit` green when the tag matches a book contact with a runtime key and
  `join_rules::crossing_verdict` (and Signet's blocks) allow the ride, red otherwise, with the hover line "You don't know
  anyone down this line." (or the contact-join refusal). The reads are the host lamp's (`LampReads`, two-second look).
- *The ride.* The authority sends packet 84 to a joiner for a full run-up ride into **any** working arch with a line (not
  only the one naming it), carrying the rider's lamp and the line's tag as the authority judges them **at the ride**, from
  the line and its current contacts (fix round 1): a line retargeted or a standing revoked since the last packet 83 is
  what the ride says (`gate_travel::far_ride`). J's client: a ride told `LitForYou` is the way home (D8, unchanged); otherwise the check above,
  then (fix round 2 of the 2026-12 security review, R1-M3, C5) the question "Ride on to <name>?" with **Ride on** and
  **Stay**, at most one at a time, gone after 20 s unanswered, none at that arch for 60 s after an unanswered one or a
  press, or 10 s after a Stay (`gate_travel::FarRideAsk`; the final security review, L5: the quiet time is the arch's, a
  ride told in it toasts "Ride again in a moment.", and a controller answers, A Ride on, B Stay); nothing leaves
  without the press, so a host learns nothing from a guessed tag. On
  Ride on the check runs again (still joined to A, the tag still matching B), then the ordinary joined leave and the contact join to B with `via_gate` and the new trailing
  `JoinRequestPacket.arriving_from = Some(A)` (A the verified host persona being left). The `Transit` is
  `{ persona, sign_in_generation, far_host, home_world: Option, came_from: Option }`: a joiner's has no home world and
  writes no home line; its closed Travelling screen says "The line closed." with Close only (no Go back).
- *B's handshake.* `via_gate` with `arriving_from == Some(x)`, `x` not the verified rider: seated only when B honours lines
  and a working arch's line names `x` while `x` is on B's current line list (`gates::line_for_rider(world, x, list)`, the
  lamp's own predicate); the arrival is at that arch, in S12c's cart. The door (contact or letter) has already admitted the
  rider; a forged `arriving_from` only chooses where an admitted rider stands. Otherwise today's rule.
- *Dedicated server and `--no-lend`:* unchanged. They honour no line, so no tag (all zeros), no packet 84 and a refused
  ride on.
- Coming back is the same rule the other way: a ride on B's arch whose line names A.
- *A joiner's Transit and a saved home line (fix round 1).* A joiner's Transit (no home world) ends once its crossing has
  landed (`Transit::ends_on_arrival`), never stands in for the disk's home line in the way home (`Transit::leads_home`),
  and owns no home-line row (`Transit::owns_row`), so a Close after a failed onward crossing spends nothing. A home line
  saved by an earlier ride out to the same host survives the onward crossing, landed or closed, and the way home still
  finds it.
- *Known limits, stated plainly (independent review).* (1) A receiver can test guessed npubs against a tag and see, within
  one connection, which lines run to the same destination (the salt is per connection; a reused slot gets a fresh one).
  (2) `arriving_from` is a claim, evaluated after B's door has admitted J: it only chooses where an admitted rider stands.
  If B refuses the onward join, J is already in the lobby (it left A by the ordinary leave) and can rejoin A only through
  the ordinary join flow; there is no Go back for a joiner. The owner's three-host test still stands for the real
  network (relays, punching, two machines).
- *Tested end to end (S12f).* The headless game harness drives a joiner riding on across three worlds
  (`test_game_harness::tests::gate_crossing::game_harness_a_joiner_rides_on_across_three_worlds`): A's host rides out
  of A to B; B's line is set to C, the joiner's lamp is green, and packet 84 at the ride carries `Lit` and C's tag under
  the connection's salt; the joiner leaves B, rides on with a joiner's Transit (no home world, came from B) and lands in
  C in the arrival cart of C's arch naming B, the Transit ended and no Go back. Its way home is as built: a ride through
  C's arch (naming B) rides on back to B, landing at B's arch naming C, and once B's line names the rider again, the ride
  through it reopens A locally from the home line kept on disk.

**Not built / known limits.**
- **Joined players get nothing yet (S6b).** No maker row from a joiner's capture, no "Drawn here by" or "holds this mark" in a
  joined viewer's plaque window, no joined "Show this is mine" or "Open a Plan file" upload, no check by the authority of a
  joiner's reported capture, and no joiner under `plans_from_outside` or the refused-marks list. The plan's "From S11" list
  under S6b names each one, with the review's item **m4**: a claim's design hash is not yet checked against the mark's row
  (harmless while the caller reads it from the body it holds; under S6b's wire a client holding the secret for design A
  could record a holder line under design B). **m4 is deferred to S6b and has no code in S11.**
- A mark can be shown as yours only on the device and persona that made it, and never if it was made signed out.
- Only seat 0 has a persona, a table window and "Save to file"; another split-screen seat captures signed out and has no
  folio.
- A refusal holds only for carried ancestry; a maker can strip it, and a file with no mark escapes (T6). Two words are broad.
- A Commons still protects a refused build's blocks from everyone, the host included (§3.6, amended).
- The first read of a refused-marks file that is already unreadable refuses nothing (it says so on the panel).
- Marks link to a person only as §3.7 says; two marks show 8 bits, so two words are a label and not an identity.
- One maker per shape whatever its kind (`design_hash` ignores `kind`); the first capture of a shape is its maker.
- `GameState::press_save_to_file` and the panel's buttons are covered by rule-level tests and not by a click through an OS
  dialog; the export-is-never-gated rule is pinned by `export_is_never_gated_by_plans_from_outside` at the rule
  (`save_request` takes no policy).

## 4. Travelling: what crosses with a person (B1)

A player who goes from world A to world B is an ordinary joiner in B:
- **Nothing in their inventory crosses.** Their things in A stay in A (their own save, or A's per-player sidecar).
  In B they have whatever they last had in B (B's sidecar), or the new-joiner start.
- **Their folio crosses**, because it lives on their device (§3.3).
- **Their standing, keepsakes and deeds do not** (B6).
- **Their identity** is what B's host admits them by, exactly as today.

## 5. The railway Gate (B7, B8, B11)

### 5.1 Parts
- **`GATE_ARCH`** (block 392; reuses stone-brick layers): a frame 3 wide and 4 tall over one `TRACK` cell.
- **One line early, a junction later (owner, B28).** The arch is an ordinary crafted block (stone bricks and
  track; the recipe is set at build) that anyone can make from the first day, in any world, whether or not it
  has Places or the turn. **A world may hold one working arch on that footing: one line to one friend's world.**
  That is enough for two friends to join their worlds for an afternoon. **A Station** (the Great Work, W §3.7)
  is what makes a place a junction: a place with a finished Station may hold up to 4 more working arches (2 for a
  lesser Work; a Work is raised once in a Place, W §3.1). A further arch built without that allowance looks right
  and stays dark,
  and looking at it says "One line runs from here. A Station lets a place hold more." The numbers (1 and 4) are
  first guesses [P].
- **Two kinds of line, one arch block (owner, B26).** An arch works in any world. A line runs while both of its
  worlds are up: between two worlds hosted from players' own computers that is while both are playing; an end
  that lives on a Keep is always up. **A Keep arch looks slightly different** [P for the detail]: the same frame
  with a lit keystone at the top of the arch and a lamp that burns steadily; an ordinary arch has a plain
  keystone and a lamp that is lit only while the far world is up. It is the same block, drawn from whether its
  world is running on a Keep, so moving a world onto a Keep changes its arches with no rebuilding. **Verify at
  slice start** how a world learns it is running on a Keep (`--keep-world`), and how a crossing joins a Keep
  world (its own way in, with the owner's chosen contacts, B25).
- **`SIGNAL_LAMP`** (block 393; reuses the lamp layers): stands beside the track at the start of the run-up.
- **The run-up**: at least 16 straight, level `TRACK` cells leading to the arch. At powered-rail speed that is about
  5 seconds, which is the time the client uses to reach the other world.
- **The buffer**: the cell under the arch. A cart that is not crossing parks there, as at any terminus.

### 5.2 Naming the other end
- The host, or whoever has operator rights (in a turned place, a member too), sets the arch's
  **destination**: one of the host's own contacts at Kin or Kith. The arch stores that contact's persona key in its
  block entity (`World.gates`, **`WorldSave` field 70**, names a person, **dropped by world export**).
- The arch shows the contact's pet name **only to a viewer who has that contact**; everyone else sees "A line to
  another world."
- **Both ends**: the line is open only if the destination host has an arch whose destination is this host (§5.3,
  step 3).

### 5.3 Riding through
1. A player rides a cart onto the run-up. Their client checks, locally: is the destination in **my** contacts at Kin
   or Kith? If not, the lamp shows red to them ("You don't know anyone down this line.") and the cart will park at
   the buffer.
2. If so, the client starts the existing join preparation in the background (`online_prep`, the sealed offer on
   the rider's relays) with one added field in the offer payload: `arriving_from: <this host's persona key>`.
3. The destination host admits by its existing rule (the rider is its contact at Kin or Kith, or holds a letter,
   §5.6) and additionally checks it has an arch naming `arriving_from`. No arch: it answers with reason `NoLine`.
4. **Green**: an answer arrived and a candidate is reachable. **Red**: anything else (unknown contact, host not
   running, refused, no line, timed out). The lamp is drawn per viewer from their own client's state.
5. A cart reaching the arch cell with the rider's lamp green **crosses**: the client leaves this world by the
   ordinary `leave_world` path (saving exactly as leaving does today), then, instead of returning to the lobby,
   completes the prepared join (`GameState::begin_transit`). The cart stays behind, parked at the buffer.
6. On red the cart parks at the buffer and nothing else happens.
7. If the join fails after leaving (the other end dropped in that second), the player lands in the lobby with the
   notice "The line closed. You're back at the station." and a one-press return to the world they left.

**A host leaving their own world.** Leaving a world you are hosting stops it, so:
- If other players are in it, the host's lamp is red: "You're hosting. Others are here." A host cannot ride out
  from under their guests. (Keeping a world running while its owner travels needs a dedicated server or a second
  device, which is the operator's choice, as today.)
- If the host is alone, crossing saves and closes the world exactly as leaving does, and records a **home line** on
  the device: `profile/home_lines.json`, `{ other host's persona -> the world I left }`.

**The way home.** An arch in world B naming host A is also A's own way home:
- If the rider **is** the persona the arch names, no join is needed. The lamp is green when the device has a home
  line for B's host, and crossing leaves B and loads that local world, placing the rider in a cart at its arch that
  names B's host (or at the world's spawn if the arch is gone). Hosting again is the player's own press of "Host
  online", as today.
- If the rider is someone else, it is the ordinary crossing above: A must be running, and the rider must be A's
  contact.
- A rider who is the one persona an invite link was made for, and is not that host's contact, cannot come back by
  rail; the lamp is red for them and the invite link is their way in, as today.

Walking through the arch does nothing. Mobs, items and empty carts do nothing.

### 5.4 Arriving
The destination authority seats the arriving joiner in a fresh cart on the track 2 cells inside its matching arch,
rolling away from it at cart speed, with 15 seconds of the built spawn protection. If that track is blocked the
joiner is placed standing at the arch. (As built, rail polish: the cart brakes on the lamp's cell and holds its rider
seated there until they jump out; with no deck under the arch the rider stands on ground near it. See "As built (rail
polish)" below.)

### 5.5 What is on the wire
- Offer payload (kind 20900, sealed, runtime key to runtime key): one appended optional field `arriving_from`.
- Answer payload (20901): refusal reason `NoLine` appended.
- `ItemAction::Gate { cell, op }` appended (`SetDestination(persona key)`, `ClearDestination`). The authority
  accepts it only from the host or whoever has operator rights (in a turned place, a member too), and only for a
  key that is one of the host's
  contacts at Kin or Kith; the arch's block entity then holds the key (§5.2).
- `JoinRequest`: `arriving_from: Option<[u8;32]>` appended, so the authority can place the joiner. One
  `PROTOCOL_VERSION` bump. No relay sees any of it (it rides inside the existing sealed payloads and the direct
  connection), and no game traffic touches a relay.
- New client state: `Transit { from_world, prepared_join }`, cleared on arrival or failure.

### 5.6 Letters and visas (later slice)
For a rider who is **not** the destination host's contact:
- A **letter** is a claim signed by the destination host's runtime key (the built kind-27421 `sign_claim`
  primitive, verified through runtime key, attestation, persona): `{ traveller persona, host persona, world name,
  issued, expires (default 30 days), letter id }`. The traveller's client keeps it (`profile/letters.json`, 0600)
  and presents it inside the sealed offer. The host keeps `<world dir>/letters.json` (issued ids, revoked flag);
  revoking is local and immediate.
- A **visa rule** is the host's local list "I honour letters issued by these hosts" (contacts at Kin only), one hop,
  never further.
- This is the step up of B8. It is **off for everyone** by default and opens for a player by an admin's
  `TravelBeyondContacts` grant (§7.5).

**As built (S13, 2026-12-09; decision 09 option A, owner: "go with your recommendation").** Where this and the
bullets above differ, this wins.
- **A letter is a host-side pass, not a signed claim.** The host keeps `<world dir>/letters.json` (`letters.rs`:
  version 1, rows `{persona hex, name, issued_at, expires_at}`, at most 64, read bounded to 64 KiB, written 0600
  through the save fence). Nothing is signed, nothing is sent, and the traveller keeps nothing: the host already
  verifies who a rider is at every join (kind 21236), so a letter is checked by persona. A letter lasts 30 days;
  writing one again renews it; **Tear up** removes the row. Revoking is local and immediate. Rows are matched by
  decoded key everywhere (admission, writing again, tearing up), and a read keeps only what the game would have
  written: each persona once, as lower-case hex, lasting at most 30 days (the 2026-12 security review, B9: a
  hand-edited upper-case row was "torn up" and still admitted). A row issued later than now (this computer's
  clock went back since it was written) is not dropped: it is read as issued now, and expires no later than
  30 days from now (the final security review, L7: it used to be dropped, so a clock correction tore up
  letters).
- **Where a letter counts.** (1) The online door: `online_admission::admit` accepts a holder as
  `AdmitReason::ByLetter`, after the household's approval check an invite gets (`invite_may_admit`), with no
  bearer; the holder goes on the session allowlist and nowhere in the book. The file is read again at every offer
  and every book push, so a torn-up letter takes the holder off the allowlist at the push that follows (the arch
  window pushes at once) and a seated holder is sent out, as a dropped contact is. (2) The line list
  (`gates_host::with_letters`): a holder counts as a Kin/Kith contact does, so the host's seat may set a line to
  them (D13, `set_line_with_letters`), the line naming them is lit for them, and their Gate join is seated (D6).
  D6's read now is the pushed list narrowed to the book read now **plus the letters file read now**
  (`HostedServer::letter_holders`), so a torn-up letter refuses the next Gate join before any push. A block beats
  a letter everywhere; on an administered machine a holder counts only where an admin approved that persona.
- **Writing one** is the arch window's **Letters** section (the host's seat in their own world): it lists the open
  letters ("Carol: 27 days left", Tear up) and offers "Write a letter to <name>" for each verified remote player
  here who is neither a counted contact nor a holder. Writing needs the host persona's `TravelBeyondContacts`
  grant (`capability::can`, asked at the press; off for everyone until an admin grants it); tearing up is always
  open.
- **Not built:** visas (no host honours another's letters), the traveller's `profile/letters.json`, a letter to
  someone who has never been in the world (the window offers only players present), a line to a dedicated server
  (§5.7), and the rider side for a non-contact (a rider still needs the far host at Kin or Kith in their own book
  with its runtime key, D1 and D2: a letter lets someone the host does not count ride **in**).
- **Review fixes (FIX FIRST: 1 blocker, 4 majors, 2 minors).** A running online host looks at its letters
  every 15 s (`OnlineHost::letters_changed`) and pushes the book when they changed, so a letter that lapses or is
  torn up while hosting takes its holder off the allowlist and out of the world within 15 s. D6's read now applies
  the letters through the same fresh read of the book, blocks and household (`read_line_contacts_with`), so a
  holder newly blocked or unapproved counts for nothing at once, and unreadable blocks count nobody. The file is
  written through a private (0600) temporary file. The arch window's lists scroll, and a failed write or tear-up is
  said. A Fray host's first line list includes letters. A name that slugs to nothing no longer opens an existing
  `world` folder (`save::sanitize_folder_name`, a pre-existing bug that would also have reused that world's letters).
- **Known limits.** A holder whose letter lapsed can still reconnect in the up-to-15-second window before the host
  next looks. Tearing up a letter does not remove someone who is also in the world by an invite of this session or
  as a contact, and the window does not say so. A hand-edited file with more than 64 rows is read if it fits in
  64 KiB. A linked world folder or letters file is shared with whatever it links to.
- **What stays put.** The file names people, so it stays on the host's machine: a fork's allow-list does not copy
  it, world export and the handover pack never read it, and the web build has none of it. No protocol or save
  change (protocol 117, save 87).

### 5.7 Dedicated and public servers
A Gate's destination is a contact (a person who hosts). A line to a dedicated server (`axenstax://<operator npub>`)
is part of the letters slice, not v1. Whoever runs a public world is the operator and sets its admission; AxeNStax
runs no line, no station list and no index of worlds.

**As built (S12a, 2026-11-29).** S12a built the crafted arch and the Gate between two home hosts: one working arch per
world, one line to one friend's world. It is on branch `tier3-s12a`, was reviewed once by an independent reader (0 blockers,
1 major, 9 minors) and fixed. The plan's "S12" section (`docs/superpowers/plans/2026-11-15-tier3-build-plan.md`) carries the
status; the decisions behind it are kept with the session notes, not in this repository. **Not built:** the Station (S9; built in S12b), letters and visas (S13; letters built, visas dropped, §5.6 "As built (S13)"), the Keep arch, joiners
riding out, members or remote seats setting a line, `home_lines.json`, and a cart on arrival. Where this part and §5.1 to §5.5
differ, this part wins.

*Numbers.* Blocks **386 `GATE_ARCH`** and **387 `SIGNAL_LAMP`** (the next free ids after Cobbled Deepslate 385; §5.1's 392
and 393 moved up when S8 and S9 did not land first). `WorldSave` field **68** `gates` (not 70), so
`WORLD_SAVE_FIELD_COUNT` is 68, `SAVE_LAYOUT_REVISION` **15** (the two block ids), `SAVE_FORMAT_VERSION` 83 and
`FOOTER_FIELD_COUNTS` has `(83, [68])` (footer 82 was written by no build). **Protocol 109**: one bump for the whole slice.
It carries the two blocks, packet **83 `GateState`** and packet **84 `GateEntered`** (both server to client only) and the
trailing `JoinRequest.via_gate: bool`. Spec 02 and Spec 04 carry the numbers.

*The parts, as crafted.* There is no stone-brick block and S12a adds none, so §5.1's "stone bricks and track" is replaced.
**Gate Arch**: at the workbench, `C I C / C . C / C T C` with C cobblestone (cobbled deepslate works in the C slots, as it
does for other stone cards), I an iron ingot and T Track, gives 1. **Signal Lamp**: glass over a torch, a 2 x 1 recipe in the
hand grid, gives 1. Both are in the crafting catalogue (361 cards). Neither needs Places or a Station; anyone can make one on
the first day. The lamp gives **no block light**: what it shows is per viewer, so it is presentation only, and world lighting
never depends on who is looking.

*The arch is the keystone.* The `GATE_ARCH` block is one cell: the centre of the top row of a player-built frame, three
cells above the buffer. The rest of the frame is ordinary building, and `gates::layout_of` checks the whole unit (one
function, used by the lamp, the window, the trigger and the join):
- **Frame.** Under the keystone: the **buffer**, a `TRACK` cell that is a terminus (exactly one linked neighbour, flat, which
  names the run-up's side), and two cells above it that are empty (air only: water, a torch, snow, a flower or a grave fills
  them as much as a block does; S11b, S12a-10). On each side of the buffer across the track, a post of
  full solid blocks (not slabs or stairs) from the buffer's level to the top row, which includes the two ends of the top row.
- **Run-up.** At least **16** straight, level `TRACK` cells leading into the buffer from that one side, each but the first
  linked only to the cells before and after it (no bend, slope or branch), with a **Signal Lamp** beside the first of the
  16 (either side). The railway may join at that first cell. There is no upper limit: the check follows the straight track
  out to the lamp, however long (S11b, S12a-11; the 64-cell scan cap is gone).
- Anything that breaks the layout (a bent or short run-up, a through track, a filled clear cell) leaves the arch's lamp dark
  with "The line needs 16 straight track up to the arch, ending under it."
- **A grave in the arch.** A death on the buffer puts the grave in the cell above it, which fills a clear cell, so the line is
  out of work until the grave is emptied and broken (a limit, below).

*One working arch per world.* `World.gates` (`gates.rs`) is a table of lines keyed by the keystone cell: a destination
persona and an **ordinal**, plus a saved `next_ordinal`. Setting a line on an arch with none, or to a different persona, takes
the next ordinal; setting the same persona again keeps it; clearing removes the line; setting again takes a new one. The
**working arch** is the line with the lowest ordinal whose arch block is there and whose layout is valid (ties by y, z, x).
Every other arch is dark, and its window says "One line runs from here. A Station lets a place hold more." A line is retired
when its cell stops being a Gate Arch (break, replace, explosion, `/we`), in the `World::set_block` funnel, and a record whose
cell is not an arch is dropped at load. Only a world that keeps its Plans (`KeepRole::Keeps`) holds or honours lines: an
asleep one (a `--no-lend` host) carries the field byte for byte and honours nothing; a joined client holds none. The field
enters `sim_digest` and the authority checkpoint (crash recovery of the same world).

*Who sets a line.* Only the host's own seat: local seat 0 of the machine that owns the world, a plain local world or a
lending host (`Seat::is_host`). A joiner, a second screen seat and a dedicated server's operator are refused. The line may
name only a persona on the host's **line contacts**, which is the contact-join rule in full: Kin or Kith, plus household
approval where it applies, minus Signet blocks (`gates_host::line_contacts`). **Unreadable Signet blocks fail closed**
everywhere in S12a (no line is set, no lamp reads "for you", the far host refuses). Use on an arch in your own local world
opens the **arch window**: "Set a line" lists those contacts by pet name, "Clear the line", and the lamp's own line, "Done".
It is local UI; there is no `ItemAction::Gate` on the wire, and a visitor's Use on an arch opens nothing. A piston never
moves an arch.

*The lamp, per viewer.* A joined viewer is told, per arch in the chunks it holds, a lamp byte and `has_line`
(packet 83: a full snapshot first, then changes, at most 64 arches a packet). The lamp is **Dark** (not the working arch),
**Lit** (the working arch, for anyone it does not name) or **LitForYou** (the viewer whose verified persona the line names,
while that persona is also a current line contact of the host, so a demoted contact or an invitee never sees it). A viewer
is told no persona, no runtime key and no pet name. The pet name is drawn only on the host's own machine, from its own book.
A viewer who is not LitForYou and sees a line reads "A line to another world." as the hover line. The lamp is drawn as a
coloured glass over the lamp block: **amber** Lit, **green** LitForYou, nothing Dark. **The host's own lamp** in a world this
machine owns shows the departure check instead: **green** when the host may ride out now, **red** when the line runs but the
host may not (with the reason on a ride), dark on an invalid layout or no working line. It is **eligibility to attempt**, never reachability: green does not promise the far host answers. On the web build every lamp is dark.

*The ride out.* The trigger is in the shared `cart::tick_carts` seam: an **occupied** cart hops from the
run-up cell next to the buffer into the buffer with a **run-up count of at least 16**. The count is per cart, ephemeral (not saved), adds one for
each hop that leaves a run-up cell moving inward, and starts again on any other hop, on a stop, and when the cart goes from
empty to occupied, including a mount in the same tick as another rider's dismount (a rider who mounts a moving cart must
ride the run-up; S11b, S12a-12). A walker, an empty cart, a cart started inside the
run-up and a short or bent run-up do nothing; it fires once per arrival, in all four run-up directions. It is detected on
whichever side runs the carts (the standalone client, the `sim_events` outbox of a lending host) and acted on **at the frame
boundary**, never inside `HostedServer::tick`. Only seat 0 triggers a ride out. Then `GameState::ride_out` asks the one
departure check again (the same `gate_travel::departure` as the lamp), in this order: layout, working arch, world not moved
("This world has moved."), no remote connections ("You're hosting. Others are here."), no second screen seat ("Your guests on
this screen would be left behind."), signed in, the contact-join verdict plus the **Railway** limit ("Railway travel is
switched off on this computer."), Signet blocks and the contact row, and the contact's **runtime key now**, read from the
host's current row at departure so a rotated key is never stale ("Visit them once by invite first, then the line opens."). A
refusal shows as a toast and the cart parks as at any terminus. When it passes, `leave_world(Save, Lobby)` must **succeed**
first: a failed save keeps the rider home, starts no join and uses up that trigger (the retry is the next ride). Then
`Transit { persona, sign_in_generation, far_host, home_world }` is kept in memory, the **Travelling screen** opens, and the
ordinary checked contact join starts (`invite: None`, the chosen persona and sign-in generation carried) with
`via_gate: true`. The rendezvous Offer is unchanged, so strangers still get silence from the relay. The whole check runs
**three times**: at the lamp, at departure and at `Ready` (`join_rules::crossing_at_ready`: the sign-in generation, the host
that answered must be the host named with no handover exception, then the same verdict and Railway). A changed signer,
withdrawn approval or Railway switched off ends the crossing as a failure. No copy says the Gate proves who hosts.

*Joining the far world.* The far host's server runs one check in the join handshake, after the doors verdict and the
Keep hold and before any twin search, slot change or sidecar load: a `via_gate` join is seated only when the **verified rider
is a current line contact of this host** and the **working arch names the rider** (`gates::line_for_rider`, the lamp's own
predicate). "Current" means on both the list the game last pushed to the hosted world and the host's files read again at this join (`gates_host::read_line_contacts`: the book, the Signet blocks, the household's approvals; S11b S12a-04), so an approval revoked, a row dropped or a block added since the last push refuses the join at once. Every cause (a guest, a non-contact, unreadable blocks, no arch, an arch naming somebody else, a server that
honours no lines) gets **one refusal string, "There's no line from them to you."**, so no relationship is disclosed. A plain
join (`via_gate: false`) is untouched. A server that is not a lending home host (a dedicated server, a `--no-lend` host)
refuses a Gate join by an explicit check at the same site (`honours_lines`), and tells nobody of a ride into its arch.

*Arriving.* A seated Gate join stands on the **buffer cell under the far keystone**, when a body can stand exactly there
(an evicted column reads through); else the ordinary restore or join spawn. Bed, death state, inventory and correction debt are
restored as for any join; a rider whose saved life is dead is restored dead with no override. No cart is given, and no facing
is promised. Protection is the existing spawn protection. **Nothing from the inventory crosses**: the rider has what they
last had in that world, or a new joiner's start (§4).

*The way home.* The far host sees the rider on a cart through **its own** working arch, whose line names the rider, and
the far server sends that rider packet 84, only while the lamp is LitForYou for them. The client then checks the Transit (the
same persona and sign-in generation, the host it is joined to is the far host the Transit named, the home save still exists).
If it matches it leaves the far world and reopens the home world **offline**, with no listener and no invite
(`MenuAction::LoadWorld`, the lobby's own open): **"Host online" is a separate press** (as §5.3 already said).
No protection is promised for the local return. If nothing matches, "Your world is in your world list." and nothing happens; a
missing home world is never made fresh. The Transit is used up on return, and cleared by a sign-out, a persona switch, a new
pairing or any unrelated join. A joiner who rides a line that is not theirs is told nothing.

*The Travelling screen.* While under way: "Travelling…", "Riding the line to {pet name}." and **Cancel** (stops the
crossing; the Transit stays so Go back works). On any failure it shows "The line closed. Your world is saved." with the
specific reason below it (an offline host, the far host's "There's no line from them to you.", a changed sign-in) and **Go
back** (reopens the world locally) and **Close** (drops the Transit and leaves the world in the list). Where Go back cannot go
back, "Your world is in your world list." shows where the player is: the lobby's notice (the lobby draws no toast), a toast
only in a world. A join's own "Joined ..." toast is never taken for the reason a crossing closed.

*Scrubs.* Field 68 names a person. The owner's own save and autosave keep it. It is cleared from the ordinary export,
an imported archive, the handover transfer copy, and every fork a different owner could claim (a fork copies `world.dat` and
the autosave only after decoding and scrubbing them, and leaves out a file that does not decode, quarantined `*.corrupt-*`
copies and stray `world.dat` temp files). The handover checkpoint refuses a populated field (`validate_neutral`, at the packer
and the receiver). Joiner sidecars never carry it, and no runtime key is stored in any save.

*The web build carries none of the crossing.* The blocks, the field, `layout_of` and the lamp type are shared, so a web world
loads a save with arches in it and shows them dark. The crossing, Transit, departure, Travelling screen, arch window, the
setter's host function and packet 84's type and handler are native only (item-level `cfg`, as chat's).
`tools/smoke/forbidden-symbol.mjs` holds 17 Gate rows, and `plans_from_outside_tests::the_web_build_contains_no_gate_crossing_code`
pins each to its constant and checks the native gating of each defining module. Every Gate line is under the copy lint, which bans
its listed words on every surface.

*The Gate is off on a `--no-lend` host and on a dedicated server.* A `--no-lend` host's world is asleep (no working arch, so
dark lamps, no setter, no trigger). A dedicated server has no host seat, so no line can be set there and it honours none: its
world still loads a saved line and still has a working arch, but it holds no line contacts and refuses a Gate join at the
join handshake by an explicit check (`honours_lines`: only a lending home host does), and sends nobody packet 84. At this
commit its `GateState` packets still tell a viewer the lamp of a saved line as **Lit** with `has_line`, because the lamp is
worked out from the saved world alone; a decision taken after the review is that such a server send Dark and no line, and
that is not built yet.

**Corrections to the text above.** (a) §5.1: block ids are 386 and 387, and the arch recipe is cobblestone, an iron ingot and
Track (no stone bricks). (b) §5.2 and §5.5: the field is 68; only the host's seat sets a line, not "whoever has operator
rights"; there is no `ItemAction::Gate`. (c) §5.3 steps 1 to 5: the lamp is **eligibility to attempt**, not "an answer arrived
and a candidate is reachable"; there is no background preparation on the run-up (prepare late: the join starts after the
saving leave); there is no `arriving_from` in the Offer, no `NoLine` in the Answer and no `begin_transit`; the refusal lives in
the far host's join handshake. (d) §5.3's red lamp text "You don't know anyone down this line." is the contact-row refusals
above. (e) §5.3's `home_lines.json` and "placing the rider in a cart at its arch" were built in S12c (below). (f) §5.4: the
rider arrives in a fresh cart since S12c; protection is the existing length. (g) §5.5: the wire is `JoinRequest.via_gate`, packets 83 and 84 and nothing in the
rendezvous; `Transit` is `{ persona, sign_in_generation, far_host, home_world }`.

**Not built / known limits.**
- **A moved or handed-over world drops its lines.** The handover copy is cleared; the authority checkpoint (crash recovery
  of the same world) keeps them.
- **Each host leaves an empty cart at the start of their own return run-up** (the arrival cart, S12c, is a fresh one).
- **A grave in the arch puts the line out of work** until the grave is emptied and broken.
- **A second screen seat blocks the host** (the departure check is red), and a second seat's ride triggers nothing.
- **Administered machines:** the Gate follows the contact-join rule; there is no separate Gate limit beyond Railway.
- **A dedicated server shows every lamp dark.** It honours no line (above), so it sends every viewer Dark and no line for
  each saved line. A viewer there can still tell which arch holds a saved line (it gets a view), never whose it is.
- **Not proved by tests (the owner's two-host test):** the relay rendezvous between two real machines, the QUIC punch and the
  bunker signing. Tests stand in for the network edges. Only run-ups along -z are ridden end to end; the trigger is tested in
  all four directions.
- **Owner test precondition.** Before two hosts try it, each host's contact row for the other must hold a runtime key (one
  successful contact or invite join in each direction), their "Your relays" lists must share at least one relay, and each
  leaves an empty cart at the start of their own return run-up.

**As built (S12b, 2026-12-08): the Station, the junction.** The Station is Great Work **id 2** (`assets/works/station.json`,
Spec W §3.7 as built), raised like the Lighthouse (pick at a Cornerstone in a Town, Build steps, Keystones, the Raise; one
Work under way in a place at a time, each Work raised once). Its gift (kind `Junction`, field `extra_arches`) is the rule
of §5.1: **a world holds one working arch on its own footing (the line with the lowest ordinal, wherever it stands); a place
whose Station stands holds up to 4 more (2 for a lesser Station)**, counted in line order among the arches whose column is
inside that place (`gates::working_arches`). The gift holds while the Station's stone stands and the place is that
incarnation and alive (`works::raise::live_gift`), so a quiet place or a lost stone puts the extra arches out and the
world keeps its one line. An arch outside the Station's place is never one of its extras.
- *Every reader of "the working arch" now reads the set*: the lamp sent to each viewer (packet 83, `gates_wire::views_for`),
  the host's own lamps (`GameState::own_lamp_looks`, one departure check per working arch in sight), the departure check
  (`gate_travel_game::host_side_of`, `gates::is_working`), the cart trigger (`cart::tick_carts` counts a hop against the
  working arch whose run-up it moves in on, `gates::working_layouts`), the far host's join (`gates::line_for_rider`: the
  first working arch, in line order, whose lamp is `LitForYou` for the rider) and the way home (packet 84 is sent for a
  ride into any working arch that names the rider, `gates::names_rider_at`).
- *No new state and no wire change.* The gift is read from field 69 (the Works) and the Places; field 68 is unchanged, no
  `WorldSave` field, save layout, protocol version or packet was added (`PlaceView.works` already carries four Work slots, so
  a joiner sees the Station's state on the Site Board and in the Cornerstone view as it does the Lighthouse's).
- *The dark arch's line is unchanged:* "One line runs from here. A Station lets a place hold more." (still true in a place
  whose Station is full: it is the line the window shows for any dark arch with a valid layout).
- *A shared Signal Lamp* (review major 1): two run-ups of a junction may lie either side of one lamp block. The lamp is
  drawn once, for the first arch that claims it (line order on the host's machine, keystone order on a joined client),
  so it never shows two looks; the second arch's rider reads the first arch's colour there (a known limit; give each arch
  its own lamp).
- *Finding the platform.* A visitor using a finished Station's Cornerstone or Work Plaque can read **Boarding**.
  It explains the full or lesser allowance and whether the town is quiet. It gives the boarding gesture, including
  Place on touch. The web taster explains that travel needs the native game. The windows scroll inside the seat's
  safe area with Done kept in reach. Waiting, refused and unfinished views have no boarding guide. A joined guide
  needs the server's open Work body and a current Place view with the raised Station at the matching stone.
  A plaque still shows any waiting thanks first.
- *A direction without relying on colour.* In native single-seat play, a non-spectator may also read the distance and
  direction to a green Signal Lamp relative to their facing. The guide takes the nearest green candidate in the first
  64 lamps already painted for this seat, within render distance and 48 blocks, at most two blocks up or down.
  It checks the loaded lamp, the one adjoining track cell and its single flat link along the track, then follows
  at most 64 cells to a terminus. The lamp, track and arch must be in this Place and the ordinary D11 validator
  must put the first run-up cell there. A shared lamp, through track, missing block or uncertain route gets the
  general instructions only. A direction is no promise of a cart, a successful crossing or a friend being there.
  No map marker, contact lookup, destination, visitor list, journey record or change to authority, wire or save.
- *An older build opening a world with a Station* (review known limit): a pre-S12b build does not know Work id 2, refuses
  the whole field 69 at load and saves the world with no Works, the Lighthouse included. Open a Station world only in
  S12b or later.
- *Still not built (unchanged from S12a):* joiners riding out, `ItemAction::Gate`, the Keep arch, letters and visas (S13;
  `home_lines.json` and a cart on arrival are S12c's, below).

**As built (S12c, 2026-12-09): arrivals.** Both ends of a crossing now put the rider in a cart, and the way home is kept on
disk. No protocol, `WorldSave` field or block was added.
- *A cart on arrival (§5.4, the far host).* A seated Gate join whose life is not dead arrives in a fresh cart the authority
  spawns on the arch's run-up **two cells out from the buffer** (`gates::ARRIVAL_RUN_UP_CELL`), heading away from the arch
  at cart speed, with the joiner seated in it as any joiner who mounts a cart is (`GameServer::seat`, so the body is pinned
  and the next `StateUpdate.own_riding` tells the client). The one rule is `gates::spawn_arrival_cart`, used at both ends;
  the far side is `HostedServer::gate_arrival_in_cart`, spawning into the world and entities the authority holds at the
  join (a lending host's own). The cart is placed only once nothing can refuse the join, immediately before the
  `JoinAccept` is built (fix round 1: a join refused at the action session, the gameplay attachment or the personal
  snapshot used to leave its cart in the host's world). When the arch is not laid out, a cart already stands on that cell, or a body could not stand
  there, nothing is spawned and the rider stands on the buffer as before (else the ordinary restore or join spawn). A dead
  life is restored dead, as before; spawn protection is unchanged. The arrival cart rolls to the far end of the run-up and
  parks there like any cart (since rail polish, below: it brakes on the lamp's cell and its rider stays seated).
- *The way home on disk (§5.3, "A host leaving their own world").* When a ride out's saving leave lands, the rider's machine
  writes `{ far host persona hex -> home world folder, its created_at and seed }` (a `created_at` past 64 bytes is no
  way home, and a change that would write a file past the 16 KiB read bound keeps the old file: the 2026-12 security
  review, B10) to `home_lines.json` in the folder of the
  persona that crossed (`profile/personas/<npub hex>/`, `home_lines::path_for`, chosen from the crossing, never from
  whoever is signed in after the save; nothing is written when the sign-in changed during the saving leave, nor for a
  world whose `world_meta.json` does not record that persona as its owner), private to this user (0600 temporary file,
  renamed). A ride through a far arch that finds no Transit in memory (the app was closed while away) reads the row for the
  host the client is joined to and judges it by the Transit's own rule (`Transit::way_home`: the persona signed in now, the
  joined host the line named) and `home_lines::check_home`: the folder is one name as the game makes them
  (`home_lines::plain_folder`: lower-case letters, digits, `_`, `-`, never a reserved name, a dot or a drive prefix), a
  real folder directly under the resolved worlds folder whose `world.dat` and `world_meta.json` are plain files (no link
  leads out), and the world there has the row's `created_at` and seed and records the rider as its owner. Anything else
  opens nothing ("in your list"). The same check runs for the in-memory Transit (with the row it wrote). The row is
  spent once the home world has opened (the queued load carries it, `gate_travel_game::WayHomeLoad`; a failed,
  superseded or timed-out load spends nothing and leaves no arrival for a later load), and only when it is still the row
  that crossing wrote; it is dropped when the Travelling screen is closed and replaced by a newer crossing to the same
  host. The file is read under a 16 KiB bound as a plain file (a link, FIFO or device there is refused before any open;
  on Unix the open is `O_NOFOLLOW | O_NONBLOCK`) and keeps at most 32 rows; a file that cannot be read holds no way home.
  A change takes the file's lock without waiting (`file_lock::try_lock_exclusive`): when another process holds it,
  nothing is written and it is logged (a ride out keeps its way home for this run only). The sign-in
  generation is not kept on disk (it counts within one run of the app), so a row belongs to the persona, whichever sign-in.
- *Home in a cart (§5.3).* The world reopened by the way home or Go back is loaded as before, then (`arrive_home_by_line`,
  at the load's common tail) seat 0 is put in a fresh cart two cells out on the run-up of the arch whose line names the far
  host, rolling away from the arch; else on the buffer, when a body can stand there; else at its spawn point (also when no
  arch names that host any more).
- *Known limits.* A world not recorded as the rider's (another persona's) gets no line on disk (the in-memory way home
  still works in that run). A far cart can park before a slow client has loaded, so the rider may first see it standing at
  the run-up's end. (The cart pile-up, the unlanded row and the legacy world are S12e's, below.)

**As built (S12e, 2026-12-10): the three S12c limits.** No protocol, `WorldSave` field, save layout or block was added.
- *Arrival carts are reused, not piled up (§5.4).* `gates::spawn_arrival_cart` (both ends) first takes a cart an earlier
  crossing left: nobody rides it (`Ridden`), it carries nothing, and it is either one the Gate put out for an arrival in
  this session (the ECS tag `gates::ArrivalCart`, never saved or sent) anywhere on the buffer or run-up, or one on the
  buffer that rolled in from the run-up (its `came_from` is the run-up's first cell: it rode in through the arch and
  stayed behind, §5.3 step 5, parked or saved on its hop in; review fix). A cart placed on the buffer is not taken. The arrival's own cell first, then the buffer,
  then out along the run-up. It keeps its hull and is sent out from two cells out as a fresh one is; only when there is
  none is a fresh cart made. A cart someone placed on the run-up, a ridden cart and a laden cart are never taken or moved,
  and when one of those stands on the arrival cell the rider stands on the buffer as before. So a round trip reuses one
  cart at each end: the cart ridden through an arch parks on its buffer and carries the next arrival out.
- *A row whose crossing never landed is no way home, and is cleaned away (§5.3).* A row of `home_lines.json` now carries
  `unlanded_since` (Unix seconds) from the ride out until its crossing lands in the far world (`poll_crossing`, on
  Connected: `Kept::land`, which marks only that crossing's own row). A row with it is never a way home read from the disk
  (`HomeLines::home_for`), and every later change of the file drops such a row once it is older than an hour
  (`home_lines::UNLANDED_SECS`, `HomeLines::expire`; also a time well in the future, a clock set back). A landed row is
  never expired, and a crossing still in flight keeps its row. Go back, Close and the way home in memory work from the
  in-memory row as before (spending matches the row whatever its mark). An S12c row (no field) reads as landed.
- *A legacy world gets its row.* A world with a `world.dat` and no `world_meta.json` needed nothing new: the ride out's
  saving leave writes the world's info (`save_world` reads the legacy defaults, `created_at` from the old file's time,
  the seed, and claims the world for the signed-in persona), so the row is read from that and the way home opens it
  (pinned by `home_lines::tests::a_legacy_world_left_by_a_ride_out_gets_a_row`). The S12c limit was stated wrongly.
- *Known limits.* An arrival cart that has rolled on past the run-up (the track goes on beyond the lamp) is not taken
  again, and after the world is saved and reopened an arrival cart is an ordinary cart unless it stands on the buffer.
  A row whose crossing never landed stays in the file (inert) until the next change of the file after its hour. Two
  copies of the game signed in as the same persona at once could each clean the other's stale rows, never a landed one.
  A clock jump or suspension of more than an hour between the ride out and the landing, or the file's lock held by
  another process at the landing, leaves the row unlanded (no way home after a restart; this run's way home is in
  memory). Pin by test only: the far side's reuse is proved end to end by `test_integration::gate_join`; the home
  side's reuse shares the one rule and is not separately driven by the GPU harness. The Go back and restart paths are proved by the headless game
  harness (GPU), the far side's cart by `test_integration::gate_join`.

**As built (rail polish, 2026-12-11): what the three-device run found.** No protocol, `WorldSave` field, save layout
or block was added; every new mark below is an ECS component or client state, never saved or sent.
- *What the arrival bug was.* The S12c arrival cart was sent out from two cells out rolling away from the arch at
  cart speed, with nothing to stop it, so it rolled the whole run-up and parked at the run-up's last track cell (the
  lamp end, where the track usually ends). A parked cart ends any ride (`riding::follow` → `Follow::Arrived`), so the
  rider was stood up there, and on a slow client (or a phone) the first thing they saw was themselves standing by the
  lamp with no idea how they got there. Nothing drew the rider standing while seated; it was the park ending the ride.
  Where the run-up's far end had no deck, the dismount's `riding::settle` dropped the rider up to 8 cells to whatever was
  below, or let them fall from higher: that was "the arrival falls to the ground".
- *The arrival now (§5.4).* The cart still starts two cells out and rolls away from the arch, and it **brakes on the
  lamp's own cell**, never past it (`cart::StopAt`, a one-shot brake, spent when used, so the same cart sent off later
  rolls as any cart does), and its **rider stays seated** when it stops (`cart::HoldsRider`: `riding::follow` does not
  end that ride at the park; `riding::unmount` takes the mark off, so it lasts exactly the arrival's ride). The rider
  gets out with Jump, as from any cart; their own client tells them "Jump to get out of the cart." once the cart has
  stood still for half a second (`gate_checklist::HOP_OFF`). The stop is the furthest run-up cell, counting in from
  the lamp's, where a body could stand and no other cart stands (`gates::arrival_stop_cell`), else the arrival's own
  cell; so the rider never gets out over a drop. *Why the lamp's cell and not a few cells out* (the other design
  weighed): the lamp's cell is where the ride back starts, so the arrival cart is already where the rider needs it to
  go home (hop off, Use the cart, ride in); a cart stopped a few cells out would leave them a cart they cannot get to
  the lamp. The roll out also reads as "you came out of that arch". The scripted rider (`docs/testing/scripted-rider.md`)
  boards from there and gets off with Jump at both ends.
- *No deck under the far arch (§5.4).* When neither the arrival cell nor the buffer will hold a body, the arrival
  stands on ground near the arch (`gates::arrival_ground`): the highest spot from one cell over the track down 24
  cells where a body can stand exactly (`spawn_safety::can_stand_exactly`), in the buffer's column, the run-up's (8
  cells out) and two columns either side, so on the deck beside a gap or on the ground under a floating run-up,
  never in the air. Each cell is tried at the top of every collision box in it (a bottom slab's half cell, a stair's
  step) before its floor (`gates::arrival_ground_in`), so a platform of slabs beside the run-up is ground too. Only when nothing there holds a body does the old place stand (the restore or join spawn on the
  far side, the spawn point at home); both of those were already safe ground. Both ends use the one rule
  (`HostedServer::gate_arrival`, `GameState::arrive_home_by_line`).
- *A ride started part-way (§5.3).* A ridden cart that enters a working arch's buffer with fewer than 16 run-up cells
  behind it still rolls in and parks (nothing crosses), and its rider is now told "Start from the lamp to ride the
  line." Each seat's own client watches its cart (`gate_checklist::RideWatch`, counting hops as `cart::tick_carts`
  does): a local seat from its own world's working arches, a joined seat from the authority's latest position of its
  mirrored cart (`remote_mobs::cart_reported_at`) and the working arches packet 83 told it of. No packet was needed.
  A ride first seen within two cells of a lamp (`gate_checklist::LAMP_SLACK`) is taken to have started at the lamp,
  because a joiner hears of its seat a tick or two after the cart sets off; so a ride started one or two cells short of
  the lamp is not told (it still does not cross). The "Jump to get out" note is told only for a cart that holds its
  rider: a local seat reads `cart::HoldsRider`; a joiner, which cannot see the mark, takes a cart standing still on a
  working arch's run-up (never its buffer) with the rider still in it to be the arrival cart.
- *Use on a cart you stand in.* The aim ray meets only a track cell's thin floor slab, so a player standing in a parked
  cart's cell, or looking at the cart's body over the slab, clicked past it and nothing happened. Use with an empty hand
  now takes such a cart (`cart::cart_to_use`): one whose cell the body overlaps while the look is at least about 30
  degrees down, or whose cell box the look meets within reach and before the block the crosshair is on. It is the same
  ride the track-cell click gives (locally `cart::dispatch_cart` and a seat; joined, `InteractKind::Mount`, which the
  server already accepted from inside the cell).
- *A cart someone sits in.* An arrival cart parked at the lamp still holds its rider until a hop off; another local
  seat's (or the host's) Use on the track used to dispatch it from under them, because the dispatch set its speed and
  direction and loaded the depot's freight before the seat check saw it was taken. `cart::dispatch_cart` now leaves a
  ridden cart (`Ridden`) exactly as it is, motion and cargo untouched; only its own rider may send it
  (`cart::dispatch_cart_as` with the seat's `riding`). A joiner's Mount already refused a taken cart before the
  dispatch (`run_joiner_mount`).
- *A Jump held over from the last ride.* The wire carries held Jump, and a cart's hop-off read it as held, so a joiner
  who got out of the arrival cart with Jump and clicked it again before its client was seen letting go of Space was
  seated and hopped off on the same tick; the cart, already dispatched, rolled back to the arch empty (the scripted
  rider found this on its second ride). A cart's hop-off now needs a Jump pressed after sitting down
  (`RideState.jump_up`, fresh at every mount, so for local seats and joiners alike).
- *The arch window's checklist (§5.1).* When the arch is not laid out (so it carries no line), its window lists what
  the layout needs, each part ticked or crossed: "A Gate Arch on top", "Two empty spaces under the arch", "Track under
  those, ending there", "Solid blocks up both sides", "16 straight, flat track pieces leading out", "A Signal Lamp
  beside the last track piece", then "A contact chosen for the line". `gate_checklist::layout_checks` judges each part
  by `gates::layout_of`'s own rules, even when an earlier part is missing (the run-up's direction is the buffer's one
  track link, else the side with the longest straight track); all six ticked is exactly `layout_of` saying yes (the
  unit tests hold the two together).
- *Known limits.* An arrival cart is held only while the world stays open: after a save and reopen it is an ordinary
  cart, and a rider is never seated by a reopen anyway (keeping the hold would add a field to `SavedCart`'s positional
  bincode layout, a save format change, for a state that lasts seconds). If the arrival cart cannot reach the lamp's cell (a cart stands
  there, or there is no ground under it) it stops short, and the ride back must still start from the lamp. A second
  arrival while the first rider still sits in the held cart stops one cell short of them. The ride watch's note for a
  joiner reads the authority's positions, so a ride the far host's world does not count (a cart that hops in a way the
  watch did not see) could miss the note; it never changes what the ride does.

### 5.8 The Railway Station Plan (ready-made, 2026-12-11)

**Why.** Laying a working arch by hand means knowing every rule of `gates::layout_of` (§5.1). The game now
ships one ready-made Plan, the **Railway Station**, so a player can put a working layout down without knowing
them. The owner asked for it to look like a station ("Can't be just a box"): a small country station.

**What it is** (`station_plan.rs`, `railway_station_plan()`): 8 cells across, 20 along, 10 high, built only
from blocks the registry already has. A cobblestone deck under every column, with a gravel ballast bed under
the line from behind the arch to past the lamp; the buffer and 16 run-up cells of Track, and no other track;
the Signal Lamp on the deck beside the last run-up cell, under a stone slab hood, with a fence lamp post behind
it. **The arch is the station's front door** (second look, 2026-12-11, after the first renders showed it as a
grey lump behind an end wall): two stone piers two cells deep either side of the buffer (full blocks from the
buffer up to the keystone, as `layout_of` needs) rise two cells above the keystone into towers, with the Gate
Arch keystone set in their face, stone behind it, a slab between the tower tops, a stone-stair hood over the
opening on the run-up side, and a lantern on a wall cap on each tower; nothing stands behind the opening, so
the keystone and the two clear cells under it are seen from the approach and from the platform. A lower stone
buttress on the platform side steps down with stairs, and a lamp on a wall stands each side of the arch at eye
height. **The line is open to view:** no fence beside it, only two lamp posts and the signal's. Beside the
run-up, a raised platform (a stone edge and oak boards) with stone steps climbing onto it at the far end and
benches (spruce stairs, their backs to the east, facing the track). A waiting room (spruce log corners, a
cobblestone course and oak plank walls, glass pane windows, a spruce door onto the platform, stair benches
against the back wall and a ticket desk with a lantern inside, a plank ceiling) sits under **one pitched roof**
of spruce stairs that runs on over the platform as its canopy: it climbs from an eave over the track (three
clear cells over the rails) and from the room's back wall to a ridge capped with spruce slabs, overhangs the
room at each end, and rests on a spruce beam over the room's front wall and spruce fence posts where the room
ends, with a cobblestone chimney through the back slope. The deck is level, so the run-up is level wherever
the station stands.

**Block state (2026-12-11).** Plans now carry each cell's block state (Spec 02 §8, "Block state in a
Plan"), so the station is a version-3 Plan with real stairs and a door, and they turn with it: in each of the
four turns every bench keeps its back to the wall, the roof climbs to its ridge and the steps climb onto the
platform, and the door faces out of the doorway (`station_plan` tests). The door is its bottom half only
(`station_plan::DOOR`, facing east, closed, left hinge): the build writes the top half with it, as a hand
does, so it costs one door. Fences, walls, panes, standing lanterns and upright logs need no state.

**Where players get it.** The Drafting Table's window has a third action of its own, **Ready-made Plans**
(`drafting_ui::TableAction::ReadyMade`), listing the Railway Station with one line under it ("A station with
a working Gate Arch and its run-up. You still need a friend at the other end of the line."). **Draw** gives
the seat the Plan item for **1 Blueprint Paper** (nothing in Creative), through `drafting::draw_ready_made`:
the seat must be able to take a Plan (alive, not a Spectator), there must be room, and the paper is taken
only once the rest has passed; a refusal changes nothing. No sign-in and no folio are needed (it is not a
Plan from outside this world, so "Bring Plans in" is not asked), and nothing is written to disk. A joined
client never opens the table (as before). `/give station_plan` (or `railway_station`) gives it too.

**Why this path.** Before this there was no player-facing list of shipped Plans: the bundled registry
(`assets/registered_plans`) feeds village generation and its content hash is part of world generation, so
a Plan added there would change villages. The engine's other shipped Plans (Satoshi's Starter Hut, the debug
and small huts) are made in code and listed in `plan_store::builtin_plans`, which every client resolves
without a stored body. The station joins that list: a joined client resolves its marker like the hut's, and
its awarded form is a shipped Plan (`plan_wash::shipped_plans`), so the Architect Plaque of a finished
station keeps it with its own name, as a village plaque keeps a bundled Plan. The Drafting Table is where
Plans are already drawn, so the ready-made list sits there.

**Placing and cost.** It is placed and built as every Plan is (Spec 05; the ghost, any of four turns, Auto or
Guided). The ordinary rule holds: every column needs solid ground at the anchor's level and the volume must
be empty, so the deck evens out the run-up on flat ground but does not bridge a drop. Building it costs its
real blocks (528 cells: 160 cobblestone, 19 gravel, 50 stone, 8 stone stairs, 3 stone slabs, 5 cobblestone
walls, 103 oak planks, 6 oak fence posts, 34 spruce planks, 72 spruce stairs, 11 spruce slabs, 12 spruce logs,
6 spruce fence posts, 1 spruce door, 10 glass panes, 9 lanterns, 17 Track, 1 Gate Arch, 1 Signal Lamp); nothing is free that is not free today
(a place's free materials apply as to any Plan). A line is still set at the arch by hand (§5.2), and the
far end still needs its own arch.

**Tests** (`station_plan/tests.rs`): the station built through the real Plan build (`start_build`,
`tick_build`) is accepted by `gates::layout_of` in all four turns, with exactly 17 track cells and one lamp;
every track cell has two clear cells over it; every lantern is held (`support::is_supported`); the Plan is
sound, built in, resolved by marker, its awarded form keepable, and every block is one a Survival player can
gather or craft; the draw costs one paper in Survival and none in Creative, and a refused draw (no paper, no
room, a Spectator) changes nothing. The station itself needs no protocol or save change. An ignored GPU test, `station_plan_shot`, renders five views of the built
station to PNG (`STATION_SHOT_DIR`, names led by `STATION_SHOT_PREFIX`). The block-state version (protocol 119,
save 89 with the books (88 alone), Spec 02 §8) adds a test that every stair and the door face the turned way in all four turns.

## 6. Red-line check

- **1, no directory**: there is no list of worlds, stations, Plans or libraries. A line exists only between two
  hosts who each built an end naming the other. Plan libraries are worlds people host. `refused-marks.txt` is a
  host's own file.
- **2, no operated servers or relays**: travel is the existing direct connection after the existing sealed
  rendezvous on the players' own relay lists. Plan bodies move between a joiner and the host they are joined to.
- **3, no central data**: names live in a world save on the operator's machine and are stripped by export; marks
  are unlinkable keys; secrets stay on the maker's device (0600); letters stay on the two machines concerned.
- **4, positioning**: the copy is travel and building ("a line to another world"), never friends, follows or feeds.
- **Grokster corollary**: the default is the safe one for everyone; there is no tick-box, flag, file or build that
  lifts B5 or B8. Raising happens only by a grant signed in the admin's own signer (§7.5), and the operator's
  reference says plainly where those controls stop (§7.10).

## 7. Safeguarding and household controls (B9, B12 to B19)

Revised 2026-11-15 after the owner's decisions on a single install. The earlier PIN "Family lock" is withdrawn
(B13) and replaced by the **machine admin**. The rule that runs through all of it (owner): **the parent is
responsible for what a child installs and for the child's identity; the game supplies the controls and sends each
request to the right person. It does not police.** The game asks "who granted this?" and never "is this a child?".
It holds no age, no date of birth and no parent-and-child record of its own.

### 7.1 Editions
A search of both repositories, the business plan, the identity projects and past session records found **no
recorded decision** for two releases (an 18+ build and an under-18 build). The owner has since settled it: **one
install** (B12). Who may do what is decided on the machine, by signature, as below.

### 7.2 What the game can and cannot see (checked against the identity app's source, 2026-11-15)
- A player is an identity key and a signed display name. Nothing says adult, child or whose child.
- In the identity app a persona can be made with its key **kept on another device**. A sign-in for it, and
  anything the game asks it to sign, then arrives on that device, wherever the player is sitting. Contacts for it
  may be approved there too.
- The app's signer offers allow once, allow always, deny, and later disconnect. **"Always" is per app and covers
  every kind of signature that app may ask for**, unless the app limited itself to named kinds when it paired. A
  person approving their own request sees which app is asking and a kind number, not the words; a signer
  approving a request made for another persona does see the words. A few sensitive kinds are never auto-signed.
- **Anyone can make a standalone persona with a name and nothing else**, there or with any other standard signer.
  The game cannot tell that persona from an adult's. No published link ties a persona to anyone responsible
  for it in a form a game can check.
- Consequence: the game's own controls must work on **who signed what**, and must hold even when nobody is
  behind a persona.

### 7.3 The machine admin (B14)
Every install has zero or more **admins**. An admin is a persona; the word matches the dedicated server's admin.

- **Claiming.** The first persona to sign in on an install with no admin is asked "Who looks after this copy of
  the game?" with two answers: "I do" and "Not now". "I do" asks that persona's signer to sign an admin claim
  (readable text: "I look after Axe'n'Stax on this computer"; no device name, which could identify a household). If that persona's signer is on another device, the
  request lands there like any other. Until an admin exists, every player has the ordinary default (§7.5)
  and no step up is available to anyone.
- **Least friction for an adult alone, but never a blanket yes (owner, B20).** Sign in and answer "I do". Each
  step up is then **its own line on the admin page, off until that line is switched on**, one signature each.
  There is no "open everything" button, for anyone: an adult may not want every one of them either.
- **More than one admin.** An admin may add another (two grown-ups who look after the machine). Adding or
  removing an admin needs an existing admin's signature. Either admin's signature is enough for a grant.
- **Where the record lives.** `<data root>/profile/admin.json` (0600): admin identity keys, an install id (random,
  never sent anywhere), the signed claims, and the admin's signed list of **admins I know** (§7.6).
  **What the signer receives (S10a, 2026-11-26):** each record's plain sentence and check words, its role and
  fields (persona keys, a capability, a time), and in place of the install id a commitment to it,
  HMAC-SHA256(install id, "axenstax-household-v1"), which the game checks against its own copy.
- **Two pairings, kept apart (so "always" cannot quietly open things).** A player's ordinary sign-in pairing asks
  the signer for the play kinds only, by name, so it can never be used to sign an admin claim or a grant, whatever
  the signer is set to. Claims and grants go over a separate **permissions pairing** with the admin's signer,
  which asks for those kinds only. The admin page says in plain words: "If you set your signer to always allow
  this one, every request made on this machine is approved without asking you. Choose 'ask me each time' unless
  you are the only person who uses it." An adult alone may choose always; that is the low-friction path.
  **Verify at slice start** whether the identity app's existing never-auto-signed permission-statement kind fits
  a grant; if it does, use it, and every grant is then a real prompt whatever the signer is set to.
  **Amended (S10a, 2026-11-26).** The record kind is a new **admin record kind**, picked from the unused range and
  never published; it is never 30420, no 30420 verifier accepts it and the admin verifier accepts no 30420. Each
  pairing asks for its kinds by name on the QR code (`perms`), and the game itself refuses to ask a session for a
  kind outside its list. A pasted `bunker://` address cannot carry that list, so **the permissions pairing is QR
  only**, and **on an administered machine so is player sign-in**: a play session paired without the list (pasted,
  or from before S10) is ended when the first admin claims, and that player pairs again by QR.
- **What the admin is shown.** Because a signer may show only a kind number, the game shows the full request on
  its own screen first (who, what, once or always) with a four-word check phrase, and the same phrase is the
  grant's readable content. An admin who cannot see the game's screen should answer no.
- **The whole-computer lock (optional, B15).** An admin may choose "Lock this for the whole computer". The record
  is then written to a system location only the computer's administrator can change (Linux: under `/etc/axenstax/`
  through the system's privilege prompt; Windows: a machine-wide folder with administrator-only write). Every
  build (package, portable or otherwise) reads the system record first and, when it exists, ignores a per-user
  one. Not offered where the system has no such place (Android: see §7.10).
  **Amended (S10a, 2026-11-26).** S10a builds the **reader only** (system record first, then the per-user one);
  there is no writer yet and the admin page does not offer the lock.
- **Recovery.** A lost phone or key: the computer's administrator removes the system record; without the lock,
  removing the per-user record does the same. Both return the install to "no admin" and the ordinary default. The
  admin page, like every other player-facing page, says only "If you lose your signer, whoever administers this
  computer can reset the game's admin." The game's pages and guides never give the steps: that would be a how-to for a child (the red lines' "facilitate,
  never induce"). The steps live in this spec and the operator's reference only.
- **After an update.** An existing install has no admin until someone claims it. It keeps working exactly as
  before; the question is asked once at the next sign-in.
- **The admin's own seat.** An admin option, "Ask on my phone each time I play here", ends the admin's session
  when the game closes, so the next person to sit down is not the admin.

### 7.4 Players on an administered machine
- **A new persona cannot sign in until an admin approves it** [P: not among the owner's decisions; put to the owner]
  (one signature, "<name>, <short key> may play
  here"). This is on from the moment an install has an admin, with no exception for a machine whose other players
  use local seats. A persona made on the side therefore goes nowhere on that machine.
- **Look-alike warning.** If a persona's display name matches one already known on the machine or in a player's
  contacts but the key differs, every surface that shows it says "A different person from the <name> you know"
  and shows the short key. (Name clashes already get a key suffix in multiplayer; this builds on it.)
- **Approved contacts (interim, B17).** For a player who is not an admin, only contacts an admin has signed off
  count for online admission, for joining, and for guest sign-in. One approval per friend. A switch on the admin
  page ("New contacts need my yes", on by default for non-admin players) turns it off for households whose identity
  app already does this. It can be retired if contact approval becomes readable from the identity layer.
- **Players with no persona** (someone on a local seat) hold the local-play default only, with no online play by
  contact and no chat, and can be given nothing more, because there is nothing to attach a grant to. An admin's
  limits (§7.5) still apply to them.

### 7.5 Capabilities, grants and limits (replaces the capability resolver of the first draft)

```
enum Capability { NameTravels, TravelBeyondContacts, Sats, ChatAnyone, LanPlay }   // append-only; Sats is a reserved slot
fn can(player: &PlayerRef, cap: Capability, ctx: &PolicyCtx) -> bool
```

**The ordinary default** (no grant needed; what every player has today): local and split-screen play, online play
with contacts, typed chat with contacts, washed Plans in and out, the railway to contacts' worlds. Play on the
local network (LAN play) is part of the default only on a machine with no admin; on a machine that has an admin it
is the `LanPlay` line below, off until the admin turns it on (owner, B29).

**Step up (needs a grant):**

| Capability | Opens | Who can grant |
|---|---|---|
| `NameTravels` | attach a name to a Plan that leaves a world; claim past marks (§3.4) | an admin |
| `TravelBeyondContacts` | letters and one-hop visas (§5.6) | an admin |
| `Sats` | a reserved slot only: no admin line, no grant path, no request (owner, B23) | nobody; nothing is built |
| `ChatAnyone` | typed chat with people in the same world who are not contacts | an admin, as its own line, off by default (owner, B22). The world's operator must also allow it; an operator can only tighten. **Amended (S10a, 2026-11-26):** there is no admin line and no request for it until grants travel on the wire; the server checks both parties and caps every remote seat at `Approved`, so the line could not work before the joiner can present its grant. The capability and its verifier exist. |
| `LanPlay` | playing with other machines on the local network (hosting or joining there) | an admin, as its own line, off by default (owner, 2026-11-16, B29) |

**A server is reached through a contact or a Keep, never by a bare address (owner, B24).** A player may join a
world only when the persona that hosts or operates it is one of their contacts (for a non-admin player, an
approved contact, §7.4), or it is a Keep of theirs or of such a contact. An address is only the route; the server
must prove it is run by that persona before the join goes ahead (the built signed server identity; **verify at
slice start** that every join path, including a direct address, a room code, a Keep link and the WebSocket path,
checks it). A room code or an invite link is likewise only a way to find a world: it admits nobody the host or
Keep owner has not chosen (a contact, or the one persona an invite was made for, B25), so a link passed on to a
stranger does nothing. To use a new server a player adds its operator as a contact, which on an administered
machine is the admin's one approval per friend. So there is no separate "join by address" line. The rule applies
on every machine, administered or not. The one exception is play on the local network, between machines in one
house [O] (owner, 2026-11-16, B29): on a machine with no admin it is unchanged, and on a machine with an admin it
is off until the admin turns on the `LanPlay` line. `LanPlay` is a line for the whole machine, not for one
player [P]: local seats with no persona have nothing to attach a grant to, and one screen is one household. A player with no verified key exists only on local split-screen
seats and, where `LanPlay` is allowed, on the local network, and a guest-open server can be reached only on the
local network, or by a signed-in player whose contact operates it; there is no case of joining a stranger's server
with no key.

**Amended (S10a, 2026-11-26): what S10a enforces, and what waits for "join proof".** The proof that the live host
is the persona it claims (a per-host-start key bound to the channel, locality judged on-link, `wss://` pins, Keep
owner proof, invites bound to one persona) is its own project, **join proof**, outside the Tier 3 sprint. Until it
lands: a host's room-code or invite door admits only a persona in the host's book; a join goes ahead where the
engine already verifies the host's persona only when that persona is in the joiner's book (an online contact or
invite join, on every machine, checked at `Ready`; **a pinned dedicated server and a join continued after a world
handover only for a non-admin on an administered machine**, because elsewhere the pin proof and the tester's own
servers keep today's rule); a verified host that is not the persona the joiner picked is refused unless a world
handover moved the world; and a join with **no proven host** (a room code, an unpinned address, a Keep)
is **refused for a non-admin on an administered machine** and unchanged elsewhere. **`LanPlay` is enforced by
door** until join proof can judge a peer's address: where it is off the LAN door admits nobody and "Games on this
network" is refused (the room is still announced on the network). **The web build has no network join**: a
keyless join is allowed only on the local network, and a browser cannot tell a local server from a stranger's
same-origin one, so the web "Join Game" and the kiosk auto-join are removed from it.

**Amended (S10a review fixes, 2026-11-27): live revocation, as built.** A grown-up's change bites when it is made,
not at the next use. Every join and every world keeps the **arm** it was let in by, and at each household change
(a record kept, a persona signed out) the game asks each of them again:
- **Pending joins.** A join still connecting (a Fray join by room code or local room, or an online contact or invite
  preparation) is cancelled if its arm is now refused, and each join is checked again just before it attaches
  (a Fray join before its client is installed, an online join at its `Ready`), so one that was refused while it
  connected never installs a client. A signed
  join's signer is asked once more at the transport send, so a join signed before another persona signed in never
  goes out. Each also keeps the sign-in generation it was checked under (see below).
- **A host still preparing.** An online host that is still preparing is cancelled when "host for others" is refused
  or its persona is no longer the one signed in, and checked again when the preparation commits: a refusal gives
  the router's port back and ends as an error.
- **Signing the owner out ends the visit**, and every pending join, whatever the computer would let a signed-out
  seat do. A visit that kept no arm ends too (it fails closed).
- **Seated visitors (R2b).** A Host Game (Fray) host asks every seated visitor again, by the door they came in by
  (the code, the local network door, an invite) and the key they proved, and releases anyone it no longer admits
  with the doors' one sentence. This runs at a household change, and also when the host's contact book changes
  (including a Signet contacts sync that removes a friend), so a code visitor whose door was that entry goes too.
  Only a Fray host has doors. An online host (by contact) has none: it runs its allowlist again over every seated
  visitor (see "Online hosts admit by allowlist" below) and releases anyone the list no longer admits, with the
  reason the list gives.
- **The RevokeGrant line.** Withdrawing a grant is a signed `RevokeGrant` record that names the grant's record, its
  subject and its capability. The line it withdraws is read from the revoke, never from its target, so "always"
  stays withdrawn after a restart, a revoke also ends an earlier `Once` for the same line, and a revoke still holds
  when its grant's own admin has since been removed. A revoke withdraws a permission only. A `RevokeGrant` whose
  target is on this computer and is not a grant on the line it signs (a limits row, a switch, another revoke, a grant
  on another line) is refused when it is kept, and the fold ignores one that is already in the file, so such a record
  can never lift a limit. So is a revoke naming a membership row (an admin's claim, add or removal): that row is on
  disk, only kept apart from the grants, so it is a row of the wrong kind and not a missing one, and the line the
  revoke signs stays as it was. Only a target that is in no record at all (a `Once` grant after a restart, a
  removed admin's grant) is accepted and still ends its line. A plain `Revoke` withdraws exactly the one record it names (an approval);
  one aimed at a grant in force, or at anything but a grant or an approval, is refused.
- **The grants file is version 3.** `grants.json` was bumped because a bare revoke in a version 2 file meant
  "withdraw the whole line", and now withdraws one record. A grants file of any other version, version 2
  included, is read as damaged: the household is restricted until the file is fixed or deleted, with the usual
  "can't be read" line. There is no migration; the format had not shipped, so only development profiles hold a
  version 2 file. `admin.json` and the system record keep version 2.
- **The limits base.** A limits record carries the sequence number of the limit set it replaces. A record whose base
  is missing or no longer current is refused, and the page says "Another grown-up changed these settings. Check
  them again.", so two grown-ups cannot silently undo each other.
- **Clearing the old Signet blocks** is a signed record (`clear-carried`) from an admin. It is made through the same
  confirm-and-sign flow as the other records, and only the store keeps it, under the writers' lock with the signer
  checked against the current admins. **The record is written first and the list is cleared second.** If the record
  cannot be saved, nothing is cleared and the page says it could not be saved (an input or output error is never
  reported as "not an admin"). If the record was saved and the clearing then failed, the record stays, the list
  stays, and the page says the blocks were not cleared; the clearing is finished the next time the page opens its
  store after the game starts, provided the latest kept record is signed by someone who is still an admin. Clearing
  a list that is already cleared changes nothing (the file is left exactly as it was, including who cleared it), so
  a replay is harmless. A record whose signer has since been removed is not finished: removing an admin never
  loosens anything. The removal also ends the record, as it ends that admin's grants and approvals, so adding the
  same admin again does not bring an unfinished clearing back: opening the page then clears nothing, and a
  clearing needs a new signature. The game does not look for an unfinished
  clearing at start-up, only when the grown-ups page opens.
- **A computer with no admin has nobody to clear them.** There the carried list is cleared by the next re-pair of
  the Signet contacts sync (`persona_store::note_signet_repaired`), which records the persona signed in. Where an
  admin exists, a re-pair changes nothing: only an admin clears the list, and a re-pair made while an admin existed
  never counts later.
- **A shared screen** (above) also sends no chat from a screen with no verified owner, and forgets what the last
  player typed (recall, cursor, draft) when the seats change. A Save As of a world file reads the persona who
  asked once, before the world is packed, and asks the Plans-out limit for that persona at the start and again at
  the file commit (the destination chosen); the commit's answer and the file write both hold the household
  writers' lock, so the limit read is the one in force as the file is written. The persona signed in at the commit
  is asked too, and a refusal at either writes nothing. A restriction made by another process after the commit
  check is out of scope.
- **The sign-in generation.** The signer keeps one counter, held with the signed-in persona behind one lock (the
  sign-in publication), that moves whenever a sign-in is published: a sign-in's commit, the confirmation of a
  restored signer, the same key paired again, and a sign-out (when somebody was signed in). Merely loading the
  existing signer for a join (`restore_signer`) reads the counter and moves nothing; the one exception is a session
  on disk that is another pairing's, which signs this copy out, and that moves it. Every pending join (a Fray join
  by room code or local room, an online contact or invite join, a dedicated-server join), every visit in progress,
  and every online preparation (host or join) carries the generation it was checked under. Any change stops
  them, with the line "The sign-in on this computer changed, so that stopped. Try again." Where it is checked: the
  per-frame pass (a sign-out in the lobby and a restore are seen at once), before a Fray join attaches, at an
  online join's `Ready` and before it starts, before an online host is built, before a guest join's request is
  sent, and at the signed send, which compares the whole seat (persona and generation), so the same key paired
  again between signing and sending sends nothing. A host commits as the persona that was checked, not one read
  again. Restoring the signer for a join that was checked refuses when the restore signs the seat out or was made
  under another generation. The rule stops a join outright rather than asking the new seat's gate again. **A
  running online host is not closed by a sign-in change on its own**: the household's rules and its owner being
  signed out still close it, as described above.
- **One lock for every commit.** A check made earlier can be overtaken before the action it allowed, so each action
  that cannot be taken back compares the generation and acts while holding the sign-in publication lock, which no
  sign-in, sign-out or re-pair can take meanwhile. The actions are: the signed join request's send; the guest join
  request's enqueue (the WebSocket dial comes first, outside the lock); the online offer's publish to the relays;
  the runtime attestation's write to disk; the `last_joined` write for a visit; and the publishing of a built
  online host. A refusal sends or writes nothing and says the sign-in line above. An online host is built first and
  compared again under the lock as it is published: a sign-in published while it was built, the same key paired
  again included, tears it down (no server, no online host, the router's port given back).
- **A checked seat that had an owner never becomes a guest.** If the seat that was checked had an owner, a join
  whose session is missing, unreadable or fails to restore stops with the sign-in line instead of going out as a
  guest join. Only a seat that was signed out when it was checked joins as a guest.
- **A contact or invite join keeps its gate's generation.** The online preparation takes the generation from the
  gate the contact or invite handler asked, and never reads the counter itself. A sign-in published between that
  gate and the preparation's start stops it before any worker starts (no router or relay work). A join with no
  gate of its own is not prepared.
- **An online join at `Ready`** asks the gate again, then restores and checks the signer, and only then records
  the visit, in the contacts of the persona that was checked (not whoever is signed in by then), and then begins
  the handshake. A restore that rejects the join records no visit.
- **A session is only used for its own persona.** The play session file records the key of the persona it was
  paired for, written in the same file replace as the session (its other fields keep their meaning, so an older
  build still reads it, and the session's fingerprint does not change). A sign-in writes its session before it
  caches the persona, so one stopped in between can leave a new session beside the persona cached before. On a
  machine with no admin, startup publishes the cached persona only when the session's key is theirs; otherwise it
  clears that session (if it is still the same file), publishes nobody and starts signed out. The cached
  persona's file stays, so a later start publishes it with no session behind it.
  A restore that finds the bound session recording another persona's key clears it and signs this copy out. A
  session file from before this rule records no key and still restores on a machine with no admin (nobody is
  signed out by the upgrade), but its signer's key is checked before what it signs is used: the runtime
  attestation is written only if the persona signed in (as checked) signed it, and the signed join request goes
  out only if that persona signed it. One signed as somebody else writes or sends nothing, clears that session,
  signs this copy out and says the sign-in line. At an online join's `Ready` such a session has shown no key yet,
  so that visit's `last_joined` is not recorded; the join goes on and is checked at the send. The owner's own
  first signature (the attestation or the join) rewrites the file with the owner's key. On a machine with an
  admin a restore already needs the signer to answer the local challenge for the cached key.
- **The router's port is given back at once** by every refusal for the sign-in that comes after a mapping was
  obtained: a host start, a join start, a host's teardown, the attestation's refusal, and a join whose offer could
  not start. Each releases the mapping explicitly rather than leaving it to be dropped.
- **The household's own sign-out is not a sign-in change.** When the household watch signs the owner out (a
  grown-up's change on the page or in another copy of the game), what that ends is told the household's line, "A
  grown-up on this computer changed who you can play with." (a host's preparation is told "...so your world is
  closed to visitors."), not the sign-in line, even though the counter moved too.
- **Not covered.** My Servers' record of a dedicated join is not one of these commits and is not under the lock.
- **The preparation's attestation.** The signature a phone makes for an online preparation's runtime key goes back
  with the preparation and is written to disk only when the game takes that preparation again while it is still
  current (not cancelled, not refused, same generation). One cancelled, or overtaken by another sign-in, while the
  phone was being asked writes nothing.
- **A dedicated server joined by operator key** is asked again once the relays have answered, before the game
  dials: the join's arm is checked under its generation, a refusal dials nothing, and nothing is recorded in My
  Servers.
- **Online hosts admit by allowlist.** An online host (QUIC, by contact) hands its server an allowlist and never
  an open door: the host's own persona, the contacts in its book who count under the household's approvals, and
  those admitted this session by the invite's bearer, less anyone blocked. A first host with no contacts admits
  itself and no stranger. Every push of the list is worked out again from the host's current book, approvals and
  blocks.

**A grant** is an event signed by an admin's signer: `{ subject identity key, capability, household commitment or
"home", scope: Once | Standing, issued, expires }`, with a plain-sentence content field so a signer that shows content
shows something readable. The **household commitment** is HMAC-SHA256(install id, "axenstax-household-v1"), never the
install id itself: the id stays on the machine, and the game checks the commitment against its own copy. `Once` lasts until the game closes. Grants are kept in `<data root>/profile/grants.json`
(0600). The admin can revoke any grant from the admin page (one signature). **Amended (S10a, 2026-11-26):** disconnecting
the permissions pairing in the signer **stops new grants only**; grants already signed stay until "Revoke" on the
admin page withdraws one.
The event kind is picked from the unused range at build; it is never published to a relay by the game.

**Limits (tightening, per player or for the whole machine).** The admin page carries the switches the withdrawn
Family lock had, now signed and not PIN-guarded: play in other people's worlds; host
for others; railway travel; bring Plans in from files; send Plans out to files; typed chat (`Blocked`; the
existing tightening file is folded in); the Grown-up panel; guests (§7.6). All default to allowed, except guests,
which default to Local game only.

**The resolver.** `can = granted(by an admin of this machine, or a travelled grant accepted under §7.6)
&& !limited(by an admin) && allowed(by the operator of this world)`. Default deny for every step-up capability.
`charter::comms_level` becomes a thin reader of `can`, with behaviour unchanged until a grant exists.
`PlayerSlot.charter_allows_sats` is left as it is (B23). `LanPlay` is the one capability the resolver allows with no
grant, and only on a machine with no admin; the generic deny test skips it there and nowhere else. The grant type has a private constructor; only the
signature verifier can make one.

**Requests.** A player who lacks a capability sees "Ask" beside the locked thing. The request goes to the admin's
signer over the admin pairing, which may ask for grant signatures and nothing else. The admin answers once,
always, or no; "no" may carry "don't ask again" (kept locally, cleared by the admin). Play never waits on an
answer.

**A shared screen.** Anything every seat can see or hear takes the tightest seat's permissions.

**Signs and books (Tier 3 books, as built 2026-12-11).** A sign and a book are words other players read, so
the typed-chat limit covers them: a seat may write one only where `chat_rules::send_refusal_now` lets it type
chat ("Writing is off on this computer."), a shared screen with an unidentified seat writes nothing, a joined
seat never writes ("Signs and books are written on the host's own screen."), and a screen at `Blocked` sees
no words another player wrote ("Writing from other players is hidden."). At `Approved` a reader sees only a
writer its typed chat would hear; a writer that cannot be judged is hidden. The rules are rechecked while a sign or
book is open, a draft reaches the world only when published, and Plan names show as "Plan" on a `Blocked` screen.
Guardian copy covers writing when it is published (a sign's close, a book's Done or Sign). No export, import or
live handover carries a writer key, and the web build's shares carry none of its unrecorded writing (review of
2026-12-11). `writing.rs`; the world-chat foundation §3.7; Spec 08 §9.7.1.

### 7.6 Guests on someone else's machine (B16)
("Guest" here is a visitor on a shared machine. It is not the "guest" of a Place, T §7, who is a person not yet of
that place.) Two keys, each held by the right person. The host admin controls the machine; the guest's own admin
controls
what the guest may do.

- **The machine admin decides whether guests are allowed at all**: Off, Local game only, or Local game plus what
  the guest's own grants allow. Default: Local game only.
- **A guest must be an approved contact of a player who lives on that machine** (§7.4).
- **A guest's profile, worlds and travelled grants come from the guest's own Keep, and from nowhere else**
  (owner, 2026-11-15). Their Stash lives there, on their own hardware. Nothing of a guest's is fetched from
  a public relay, so a guest's grants never rest on someone else's server, sealed or not. A guest with no Keep
  signs in and plays the local game on the host's machine, with nothing carried over. **At sign-out the guest's
  profile, worlds and grants are removed from the host machine.** **Verify at slice start** how a signed-in
  persona reaches its own Keep from another machine.
- **The host can never raise a guest's permissions.** Anything beyond the local game comes only from a grant the
  guest carries, signed at home by their own admin (scope "home", which lets it travel; it is kept in the
  guest's own Stash on their Keep).
- **"I know Sam's mum" (owner).** A travelled grant counts on this machine **only if its signer is in the host
  admin's "admins I know" list**. A grant signed by a key the host admin does not know is ignored, which is what
  defeats a guest signing for themselves with a second key. Because the admin is usually not signed in when a
  guest arrives, the check is against a list the admin has signed into the admin record, filled from the admin's
  own contacts (one tap each). The list holds identity keys and nothing about who they are to anyone: it is
  "people whose say-so I accept on my machine". This rule is permanent (B21), not an interim.
- **Travelled grants expire** (30 days) and are renewed at home by the admin's signer, because a revoke cannot
  reach a friend's machine.
- **A standing grant given while the guest is away from home** applies to that machine only. (v1 has no route for
  a new request to reach the guest's own admin from someone else's machine; anything new waits until the guest
  is home. §8.)
- With no accepted grant, a guest has the local game only. This holds for everyone, adults included.

### 7.7 Operator settings (for whoever hosts)
Collected on one hosting panel page and as documented flags: require sign-in (built), allow and block lists
(built), chat level (built), `standing_deeds`, `plans_from_outside`, `refused-marks.txt`,
letters and visa rules (when built). An operator can only tighten safeguards. The operator doc states what is not
enforced.

**Layout (2026-12-11, phone fix; revised the same day after a device check).** Everything under the panel's title folds
under one heading, "Hosting settings" (`lan_ui::HOST_PANEL_FOLD`), which starts shut on a compact screen (Android, or
under 620 points tall) and open otherwise. The panel is **part of the pause menu**, not drawn over it: `menu::draw_pause_menu`
takes it as `hosting` and draws it last in the menu's scrolling part, under Switch to Creative (the right-hand column
on a short, wide phone, which grows to 460 points to hold it; under the pinned buttons on a portrait phone; the whole
body on a desktop window). So it never covers a pause button and the menu's own scroll reaches all of it; it has no
scroll of its own. What went wrong before: first, on a Pixel 8 held landscape the open page filled the screen, covered
the pinned Resume and Quit, and could not be closed or scrolled; then, with the page held to a share of the screen
(0.38 compact, 0.55 tall) at the bottom of the screen, it still sat over the menu: on a desktop it covered the lower
edge of "Your look", and on a OnePlus held landscape the shut fold covered the right end of Quit Without Saving and
the left edges of Settings and Your look, and the open one covered Save and Quit. The first tap on Save and Quit there
was reported ignored, on a phone and on a desktop. On the phone the open panel lay over the button, so a tap there
reached the panel; with the panel in the menu nothing lies over it. The headless test of a tap or click two and four
frames after the menu opens clicks it at once, before and after this change, so the desktop report is not reproduced. Tests: `menu_phone_panels_tests::the_hosting_panel_covers_no_pause_button_open_or_shut`,
`the_first_tap_on_save_and_quit_while_hosting_saves`.

### 7.8 What the game tells a grown-up
A plain "For grown-ups" page in the player guide and in Settings: what leaves this device (nothing to AxeNStax;
your identity key to the hosts you join), what other players in a world can see, what a Plan file contains, what
the admin controls do, and one line on recovery: "If you lose your signer, whoever administers this computer can
reset the game's admin." The list of where the controls stop (§7.10) is for this spec and the operator's reference
and is not put on a player-facing page. Site and guide copy says "controls for the grown-up who sets
them up", never "safe for children out of the box", and never ahead of the release that ships them.

### 7.9 What this revises
- B5: a name now travels when an admin has granted `NameTravels`, not only when the identity layer vouches.
- B8: travel beyond contacts opens by an admin's grant.
- B13: the PIN Family lock is withdrawn. A household with no identity app has no in-game admin; a player with no
  persona cannot play online by contact or chat at all, and the computer's own accounts are the control.
- `CLAUDE.md` (the comms-policy debt entry and the "gated at a real capability boundary" wording), Spec 08 and
  the world-chat foundation doc are updated by the slice that builds this.

### 7.10 Where it stops (for this spec and the operator's reference; no player-facing page carries this list)
- On a machine nobody has set up, any player with a persona of their own can claim admin. The controls for that
  are the computer's administrator account and, on a phone, the device's own controls.
- Without the whole-computer lock, the admin record sits in the game's own per-user data, so whoever can change
  that data can reset the admin. A phone has no such lock; there
  the device's own controls are what keep the game's data in place.
- An admin whose signer is set to always allow the permissions pairing has, in effect, switched the asking off.
- **Restoring an older file (S10a, 2026-11-26).** Someone who can write the game's profile folder can put back
  an older `grants.json`, from before a revoke, and the revoked grant counts again. The game does not defend
  against files being replaced by an account that owns them. The same account can delete rows from `grants.json`
  (a limits, revoke or chat-copy row), which turns that limit off, brings a revoked grant back or stops the chat copy.
  The whole-computer record in the system folder, which a child's own account cannot write, protects who the admins
  are, and only that: `grants.json` is always read from the profile folder, so it protects no grant, approval, limit,
  revoke or chat copy (2026-12 security review). This is the same kind of limit as the comms policy file.
- **An edited session file (S10a, 2026-11-26).** The permissions pairing's session file records which kinds the
  signer was asked for, and an edited file can claim that scope. This is the same kind of limit: whoever can write
  the profile folder can edit it. The signer still refuses any kind it was not actually granted when it paired.
- **Windows (S10a, 2026-11-26).** The whole-computer record's folder, `%ProgramData%\axenstax\`, is read from the
  environment the game was started with, because the build has no binding to the system's known-folder call. A process
  started with a changed `ProgramData` reads a different folder. Windows is not built now; the folder must be resolved
  through the operating system before it ships.
- A modified build ignores all of it. Control of what is installed belongs to whoever looks after the machine.

## 8. Possible later improvements

Nothing in §7 waits on a new feature from the identity layer. **A proof that a persona sits under a parent is
not wanted, now or later (owner, B21):** it would mark an identity key as a child's. A key is a key and may be
used for anything. Four things would make §7 stronger, each a general-purpose feature and never an
AxeNStax-specific one:

| Wanted | Meanwhile |
|---|---|
| One persona asking another to sign (a new request reaching a guest's own admin from a friend's machine) | new requests wait until the guest is home |
| Approved contacts readable by a game | the interim approved-contacts list (§7.4) |
| A signer that shows the words of a permission request to the person approving their own | the game's own screen and check phrase (§7.3) |
| Permission requests that are never auto-signed | the separate permissions pairing and its plain warning (§7.3) |

What ships now:

| Feature | Ships |
|---|---|
| Plans leaving a world | washed and marked by default; a name with `NameTravels` |
| Railway | contacts' worlds by default; letters and one-hop visas with `TravelBeyondContacts` |
| Typed chat above `Approved` | off by default; the admin's own line, and the operator's allowance |
| Play on the local network | unchanged on a machine with no admin; on an administered machine, the admin's own `LanPlay` line, off by default (owner, 2026-11-16) |

## 9. Tests

`an_exported_world_names_nobody` (§1 item 2: every member decompressed, decoded records inspected, an unsanitised
pack shown to carry each marker first), `an_export_with_a_plan_author_is_refused` (one holder at a time),
`an_imported_export_gives_no_joiner_the_old_owners_claims` (joined harness; the host's seat 0 keeps its Plot),
`an_imported_export_is_claimed_by_its_first_signed_in_save`,
`no_production_plan_has_an_author`, `the_tip_button_is_not_drawn_for_a_link_with_no_author`,
`sanitise_cuts_at_a_character_boundary_within_both_limits`,
`a_plan_file_carries_blocks_and_a_mark_and_no_name_or_key` (write a
Plan named with a marker string, then grep the file bytes for it), `a_hand_edited_name_in_a_plan_file_is_blanked_on_read`,
`a_host_cannot_ride_out_from_under_their_guests`, `the_way_home_loads_the_world_the_rider_left`,
`a_bad_mark_is_dropped_not_refused`, `two_plans_by_one_maker_share_nothing_in_their_marks`,
`a_plan_from_outside_shows_a_generated_name`, `a_refused_mark_blocks_its_descendants`,
`a_wrong_marker_upload_is_closed_and_counted`, `anyone_admitted_can_take_a_copy_from_a_plaque`, `a_joiner_can_auto_build_once_the_host_holds_the_body` (these three belong to S6b; S6a's tests are named in the build plan's S6 section), `nothing_in_the_inventory_crosses_a_gate`,
`the_lamp_is_red_for_a_rider_who_does_not_know_the_host`, `a_line_needs_an_arch_at_both_ends`, `a_world_holds_one_working_arch_without_a_station`,
`a_station_lets_its_place_hold_more_arches`,
`a_failed_crossing_lands_in_the_lobby_with_a_way_back`, `walking_through_the_arch_does_nothing`,
`every_capability_is_denied_without_a_grant`,
`lan_play_is_off_on_an_administered_machine_until_its_line_is_on`,
`a_machine_with_no_admin_plays_on_the_local_network_as_before`, `no_code_outside_the_verifier_can_make_a_grant`,
`an_install_with_no_admin_offers_no_step_up`, `a_new_persona_cannot_sign_in_until_an_admin_approves`,
`a_grant_signed_by_a_non_admin_is_ignored`, `once_ends_when_the_game_closes`, `a_revoked_grant_stops_at_once`,
`chat_with_strangers_is_off_until_its_own_line_is_on`, `an_operator_can_still_tighten_chat`, `a_server_whose_operator_is_not_a_contact_cannot_be_joined`,
`a_room_code_or_link_admits_nobody_the_host_has_not_chosen`,
`a_server_that_cannot_prove_its_operator_is_refused`,
`there_is_no_grant_that_opens_more_than_one_line`, `a_limit_can_only_turn_things_off`,
`the_system_record_wins_over_a_per_user_one`, `a_look_alike_name_is_called_out`, `a_play_pairing_cannot_sign_a_claim_or_a_grant`,
`an_unapproved_contact_is_not_admitted`, `a_guest_with_no_grant_has_the_local_game_only`,
`a_guest_with_no_keep_plays_the_local_game_only`,
`a_travelled_grant_from_an_unknown_signer_is_ignored`, `a_travelled_grant_expires`,
`a_guest_leaves_nothing_behind_at_sign_out`, `a_shared_screen_takes_the_tightest_seat`,
`the_web_build_contains_no_plan_file_or_gate_code` (forbidden-symbol entries),
`nothing_is_stored_on_a_server_the_player_does_not_own` (§1a).

## 10. Known limits

- **Open Plans (S6b-2): a joiner's auto-build.** Mirror and signed-in only. Since v120 the starter
  can stop an unfinished Auto job at a chest (Spec 04 §4.2k). A normal completion spills unused blocks
  at the anchor and any unpicked spill is gone when the world closes. At most two builds a key at once. A lock that needs a block still
  arriving, or that meets a whole-window install still waiting, is refused until the ack ("You don't have the blocks
  this build needs."). A leave after the debit and a crash before the next world save lose the lock (never
  duplicate it). A Creative joined build over a foreign Plot is refused at the quote (the stamp's rule). Art
  captures are never credited. No lent twins through `LentSim` were written for the panel.
- **Open Plans (S6b-1): a joined seat.** Only seat 0 of a joined game in the Mirror mode takes a copy. A Strict seat, and
  a joined split-screen seat but the first, keeps the small window with "Copies are taken on the host's own screen for
  now.". A joined copy was unmarked in S6b-1; since S6b-2 a plaque whose mark row the host vouches for gives a marked copy. Its first price line is the client's own guess
  until the host's quote arrives; the button is never disabled for want of paper, so a stale guess cannot stop a free
  copy. A read stops "Try again in a moment." after 10 s with no chunk or 30 s with no checked body, and the host's offer
  lives 30 s after the last chunk, so a seat whose window is busy that long is asked to look again. A refused take is
  unnumbered and can be dropped when a joiner receives more than its cap in one poll; the copy record then lapses
  after 60 s (the window is free again) but still answers a late accepted outcome: the paper is taken at its event
  and the Plan granted from the record's body. Up to four lapsed records are kept; past that the oldest goes, and a
  late acceptance for it is paid from the ledger's entry if that survives, else the client's window is wrong until
  the host's next inventory sync. A sent take's body file stays pinned on the joiner's computer, whatever happens to
  its record or its connection, until a refusal, a held acceptance or the Plan turning up in the bag settles it;
  past eight pins the oldest body is kept for good. Nothing sweeps a body because a bag lacks it, since the client
  cannot tell which host's bag it is seeing. The take is decided at the end of the frame, after the frame's input,
  so a window closed as the last chunk arrives takes nothing. The Fray transport keeps its queue private, so a Fray
  joiner is paced by the two-chunk credit counter alone: it bounds the chunk payload recorded outstanding (32 KiB),
  not the queue, so an honest client keeps Plan's share of the link near that (plus heads and refusals of under 100
  bytes), a client acking ahead can let more in, and a link near Fray's own 8 MiB cutoff can be pushed over by a Plan
  frame as by any other (an accessor in the fray crate is later hardening and an owner call). No transport gained a disconnect rule for Plan bodies: a slow WebSocket joiner is paced, not disconnected.
  No join proves who is hosting yet, so the joiner trusts the host it joined for the body, as for everything else it
  is sent.
- **Open Plans (S6b-1): an anonymous copy passes another host's refusal (O8).** A joined copy is the canonical
  unmarked copy, its lineage rebuilt from its own design hash. A design whose mark or ancestor one host refuses can
  therefore arrive at another host as an anonymous copy from a host that allowed it, and that host's refused list
  (which matches marks and ancestors) does not catch it. It has lost its maker's mark and its ancestor credit on the
  way. A refused list matches marks and lineage only (§3.6), so this is S11's stated limit, not a gap the copy
  opens.
- **Open Plans (S6a): old builds.** A build finished before this update has no Plan to copy, except a village building
  and a player's own build of an unchanged shipped Plan (not one a Builder was commissioned to make; and an old plaque
  whose record is exactly a shipped Plan's is given that Plan even if what was built there was empty).
- **Open Plans (S6a): names.** A copy of a player's design shows a two-word name, not its maker's title, and a second design
  can draw the same two words (256 names), while a village building's copy keeps its shipped name.
- **Open Plans (S6a): a copy is never a Master.** It cannot be the parent of a Save As (an owner call), and a vendor's direct
  Master listing refuses it. A vendor switched from Licence mode to Master mode with any non-Master Plan in its slot still
  lists it as a Master, as today (an existing vendor gap, not changed here).
- **Open Plans (S6a): the share.** A world keeps about 12 MiB of different designs (a little more when builds begun before the
  update, begun while hosting with `--no-lend`, or villages take it past, or when an exported world's kept Plans were written
  by another compressor and are rewritten longer), and a build that would pass it cannot start until some design has no
  plaque and no build left. A design whose own history has passed 1 MiB cannot be built at all. Build credit reaches 64
  ancestors, as it does for the original.
- **Open Plans (S6a): who can copy.** In the browser only the first player takes copies. A Spectator cannot take a copy. Only
  A and B work on a controller. No test runs the web build's windows (the browser smoke checks the landing page only), so
  the web rests on the wasm compile, the shared code's native tests and one tester-sheet step.
- **Open Plans (S6a): the size of the file.** A dedicated server, and a player who is hosting, will not reopen a world file
  that has grown past 64 MiB, which no writer prevents today and S6a does not change (known debt, in `CLAUDE.md`; the keep's
  part of that file is its share, the exceptions just named, a marker and a length for each body, and its binding rows;
  every copy a seat carries is saved whole in its bag as well, like any Plan). The browser's Plan cache keeps the body of
  every Plan a player has held, copies as well as their own captures, uncompressed and loaded at each start, as it does
  today (bounding it is separate work on `plan_store.js`).
- **Open Plans (S6a): a crash in a save.** After a crash in the middle of a save, a plaque that was replaced at the same cell
  since the last whole save can give the older Plan until it is rebuilt, or, when it is the chunk that was not written, can
  have no Plan or the newer build's.
- **Open Plans (S6a): `--no-lend`.** While hosting with `--no-lend` the keep sleeps (a bridge, gone with the flag): no copy
  is taken; a build finished then has no Plan to copy afterwards either (except a player's own build of an unchanged shipped
  Plan, not a commissioned one, finished while the world's keep had never been migrated, which the later migration binds);
  and a plaque broken or replaced then keeps its old binding until its column is next loaded without the flag, so a plaque put
  in its place during such a session can give the older Plan. Since S6a, a build the host's own world finishes in such a
  session never reaches the owning server's copy, so the next receive sets the host's plaque cell back to air.
- **Open Plans (S6a): a hand-edited save.** A save edited by hand can put any bytes in the keep, as in any field. The engine
  never offers, copies, exports or hands over a kept body it has not checked, and never writes an identity into the keep
  itself (every insert goes through `plan_keep::bind`'s keepable check, `install_built`'s wash, or `restore` after the
  wash): every open and every import of a world, and the personal-record write at open, drop what is not an award (a body
  that names an author, a typed title, an oversized or damaged blob) with the bindings that name it, and a handover carries
  only washed bodies. An `author_npub` in a kept Plan, or in any link of its lineage, also stops an export.
- **Open Plans (S6a): lineage hashes, the console and the receiver.** A kept Plan's 32-byte lineage hashes survive the wash
  (S11 rebuilds chain hashes when a Plan file or folio draw is admitted). Bytes already at rest in a `world.dat` file are a
  file-moving limit: they stay until the engine's next successful save of that world, and the console moves files byte for
  byte. The keep is new in S6a, so no released build holds one. The handover receiver's `archive.tar.gz` holds the sender's
  raw checkpoint until promotion, and is kept on purpose: the import receipt (v2) is checked by deriving the washed world
  from its signed member. An import in flight across the upgrade restarts.
- A host and its community always know who drew a Plan in their world (§3.7).
- A Plan drawn in single-player with no sign-in still gets a mark; as built (S11), its world records the capture as `Anonymous` and shows no maker line, because signed-out seats cannot be told apart later.
- Washing covers Plans. A world archive given to someone else still shows whatever the world's builds show; export
  strips the keys and name tables (§1), not the buildings, and not free text a player typed or pictures a player
  drew (signs, waypoint names, exhibit labels and images), which travel as they are.
- A line between two worlds hosted from players' own computers runs only while both are up. A Keep end is always
  up; that part waits for the Keep to be finished and in ordinary players' hands.
- A crossing takes as long as a join does today; on a slow link the 16-cell run-up may not be enough and the lamp
  stays red until the answer arrives (a longer run-up helps, and is a thing a host can build).
- The admin controls stop where §7.10 says they stop; this spec and the operator's reference say so, and the admin
  page carries only the one recovery line of §7.3.
- A new request for a guest cannot reach the guest's own admin from a friend's machine in v1 (§7.6).
