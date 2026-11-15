# Between worlds, and safeguarding: open Plans, the maker's mark, the railway Gate, family controls

Status: BUILD SPEC, 2026-11-15. Companion to `2026-11-15-living-world-tier3-the-turn.md` and
`2026-11-15-living-world-tier3-works-and-blimp.md`. Not built. Tags: **[O]** owner-decided, **[D]** delegated,
**[P]** proposal and default. Parts of this spec are **blocked on an upstream capability that does not exist yet**;
§8 says exactly which, and what ships without it.

The principle (owner, 2026-11-15): **only people and ideas cross between worlds, never materials.** Every world
holds all it needs to reach plenty by itself. Moving people and know-how is what speeds it up.

## 0. Calls taken

- **B1 [O]. People and ideas cross; materials never do.**
- **B2 [O]. Plans are always open.** Anyone who can see a built thing may take its Plan. There is no option to close
  a Plan and no time limit.
- **B3 [O]. No AxeNStax catalogue.** Plans spread as built things seen in worlds, as files passed between people,
  and as libraries that players host. A forked "library world" is fine.
- **B4 [O]. A name stays in its world; a mark travels.** A Plan that leaves a world carries no name and no
  identity key. It carries a one-off maker's mark.
- **B5 [O]. Washed by default for everyone**, adults included, because the game never collects age. A name attaches
  to a Plan that travels only when upstream identity (Signet) can vouch that the maker is an adult or that a
  guardian agreed. Until then nobody's name travels.
- **B6 [O]. What a world says about itself is not trusted elsewhere.** Keepsakes, standing and build counts stay in
  their world. Only what a person signed themselves can travel.
- **B7 [O]. Worlds join by railway.** A Gate arch at the end of a straight run of track, crossed at speed; a signal
  lamp; ordinary ground behind the arch; both hosts build an end and the line runs only while both agree.
- **B8 [P]. By default a player may visit only worlds hosted by their own contacts.** Friend-of-a-friend travel is
  a step up that needs the same vouching as B5. (Proposed to the owner alongside B5; the owner's confirmation was
  of the washing order, so this is the default, not a recorded decision.)
- **B9 [O]. Safeguarding is built in, not bolted on**, and is in place before anything carries a name out of a
  world and before the railway.
- **B10 [P]. The mark lives beside the Plan, never inside it.** `PlanData` does not change. (Its hash covers the
  author field, and any change to its layout orphans every stored Plan body.)
- **B11 [P]. The first railway needs no new trust machinery.** A Gate is a doorway to the join-by-contact that is
  already built. Host-signed letters and visas are a later slice (§5.6).
- **B12 [P]. One build, one safe default, steps up through a capability.** No separate adult edition (§7.1).
- **B13 [P]. A Family lock on the device** that can only tighten, as an honest interim before upstream guardian
  permissions can be read (§7.3).

## 1. Privacy fixes that stand alone (slice S0)

These are defects today, independent of everything else, and are built first.

1. **World export strips the owner.** `world_archive::pack_world_for_export` clears `WorldMeta.owner_pubkey` and
   `WorldMeta.published_to` (the handover copy already does: `handover/checkpoint/mod.rs` `transfer_metadata`).
   `owner_pubkey` has one production reader, `WorldMeta::claim_owner`, which fills an empty owner on the importer's
   next signed-in save, so nothing breaks.
2. **World export neutralises the other identity-bearing rows**: Plot, Vendor, Tip Jar, Auction and Market Hub
   owners of kind `Npub`, pet owners, the host's `players` rows' keys, and plaque `BuilderCredit.commissioner_npub`
   are rewritten to the importer-neutral form the handover copy uses for seats (`SavedAuthorship::neutralise` is the
   precedent). A test packs a world containing one of each and greps the archive bytes for the 64-hex key and the
   `npub1` string: neither may appear.
3. **The dormant public skin-publish path is removed.** `/ws publish` (`commands/builtins/workshop.rs`),
   `CommandResult::PublishOverrideSet`, its executor arm and the `beacon_publish` extern are deleted; they are
   unreachable in the shipped web build (the site stubs make them throw) and are the only code that would write a
   player's key into a public post. `tools/smoke/forbidden-symbol.mjs` gains `axenstax_openstash_publish`.
4. **Plan and plaque text is sanitised on display** with the roster-name sanitiser (control and bidirectional
   characters removed, 32 characters shown).
5. **A test pins that a Plan's author field is empty** on every production constructor, so the "Tip" button on a
   plaque (which appears only for a non-empty author) can never be reached by a mark.

## 2. Plan bodies on the authority (slice PB)

Today a host never holds a joiner's Plan: its shadow keeps a 32-byte marker, and the body stays on the joiner's
machine. Open Plans (B2), crews for joiners, the Library and a joiner's own exports all need the host to hold bodies.

- **Store**: the authority keeps `plan_store/<marker hex>` beside the world (the client's store format, decoded with
  the same marker check). Cap 4,096 bodies or 256 MiB per world, least-recently-used dropped when no laid blueprint,
  anchor, plaque or inventory marker refers to it.
- **Upload**: when a joiner mints a Plan (`ItemAction::PlanMinted`) the client follows with the body in chunks:
  `PacketType::PlanBody = 81` `{ marker, index: u16, total: u16, bytes (at most 16 KiB) }`. The authority assembles,
  checks `plan::marker(body) == marker`, decodes with the existing bounded decoder, and stores. Limits: body at most
  256 KiB; at most 8 uploads in flight and 64 a world day per joiner; a wrong marker closes the upload and counts
  one strike (three strikes: no more uploads this session).
- **Download**: `ItemAction::PlanCopy { source }` where `source` is a plaque cell, a laid blueprint cell or a
  Library slot. The authority checks reach and admission, then sends the body by the same chunks, and grants the
  marker item to the joiner's shadow. Costs the taker 1 Blueprint Paper (in a place where `Boons.free` includes
  Wood, paper is free too).
- **Take a copy** (B2): every Architect Plaque and Work Plaque window gains the button for anyone who can open it.
  The `PlanLicense` field is kept in the data for layout stability and is no longer read by any rule or shown.
- With bodies on the authority, the refusal `JOINED_AUTO_BUILD_TOAST` is removed: a joiner's auto-build starts a
  construction anchor on the authority like a local seat's.

## 3. The maker's mark and where names live (B4, B5, B6, B10)

### 3.1 In the world: names
- `World.plan_makers: BTreeMap<DesignHash, AuthorKey>`: the design hash (§3.2) of a Plan first captured in this
  world, and who captured it. Written by the authority at capture (`plan_mint`). Saved as **`WorldSave` field 67,
  `plan_makers`**; names players, so **world export drops it**.
- The plaque and the Plan's inspect window show "Drawn here by <roster name>" when the hash is in the table and
  the viewer is in this world. `PlanData.author_npub` and every `DerivationLink.author_npub` stay empty, always.

### 3.2 Leaving the world: the mark
- **The design hash.** `plan::design_hash(plan) = SHA-256("AxeNStax/plan-design/v1" || version || width || depth ||
  height || cells)`: the blocks and the size, and nothing a person typed. (The built `content_hash` also covers the
  name, the author field and the licence, so it cannot be used here.) `plan_makers` and `plan_marks` are keyed by
  the design hash.
- When a Plan is captured, the **maker's client** makes a fresh secp256k1 key pair for that one Plan. The **mark** is
  `{ pubkey: [u8;32], sig: [u8;64] }`, a BIP-340 signature by that key over
  `SHA-256("AxeNStax/plan-mark/v1" || design_hash)`. The secret half is written to
  `<data root>/profile/plan_marks.json` (0600), keyed by design hash, and never leaves the device.
- The public mark is sent with the mint and kept in `World.plan_marks: BTreeMap<PlanHash, Mark>` (**`WorldSave`
  field 68**, no identity in it, kept by export). A Plan captured before this slice, or on a build with no key
  support, has no mark and travels unmarked.
- A mark is shown as **two words** from fixed lists (the Feast-name scheme, indexed by the mark's first bytes), for
  example "Amber Heron": "Made by the hand of Amber Heron." Never as hex.
- **Lineage**: a Plan saved as a derivative keeps its parents' marks alongside (`ancestor_marks`, in the same order
  as its derivation chain), so "after a design by Amber Heron" survives washing.

### 3.3 The Plan file
`.axeplan`: `magic "AXPL" | version u8 = 1 | PlanData (bincode, unchanged layout) | mark: Option<Mark> | ancestor_marks: Vec<Option<Mark>>`.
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
recorded in `plan_makers`). Attaching a persona name to a Plan file that travels is **not built** until §8's
capability exists.

### 3.5 Text that crosses
A Plan file has no name in it (§3.3). A Plan read from a file, or drawn from a folio, is shown by a **generated
name** (two words from its design hash). The holder may name their own copy; that name lives in this world and is
blanked again if the Plan is saved to a file. Inside one world a Plan keeps the name its maker gave it, as today.
So a Plan cannot carry a written message between worlds, and the comms ceiling is not bypassed by Plan names. (A design can still draw a
symbol in blocks; that is what §3.6 is for.)

### 3.6 What a host can refuse
- `<world dir>/refused-marks.txt` and the hosting panel: a Plan or any descendant of a Plan bearing a listed mark
  is refused on upload, and standing copies' plaques stop offering copies. Marks are listed by their two words or
  hex.
- Operator policy `plans_from_outside: host | members | anyone`, default **`anyone` on a home host** (its joiners
  are already the host's contacts) and **`host` on a dedicated server**.
- Removing a build is the ordinary block edit; the host is always allowed to.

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

## 4. Travelling: what crosses with a person (B1)

A player who goes from world A to world B is an ordinary joiner in B:
- **Nothing in their inventory crosses.** Their things in A stay in A (their own save, or A's per-player sidecar).
  In B they have whatever they last had in B (B's sidecar), or the new-joiner start.
- **Their folio crosses**, because it lives on their device (§3.3).
- **Their standing, keepsakes and deeds do not** (B6).
- **Their identity** is what B's host admits them by, exactly as today.

## 5. The railway Gate (B7, B8, B11)

### 5.1 Parts
- **`GATE_ARCH`** (block 391; reuses stone-brick layers): a frame 3 wide and 4 tall over one `TRACK` cell. It is the
  gift of the Station Great Work: a place may hold as many arches as it has finished Stations (at most 4).
- **`SIGNAL_LAMP`** (block 392; reuses the lamp layers): stands beside the track at the start of the run-up.
- **The run-up**: at least 16 straight, level `TRACK` cells leading to the arch. At powered-rail speed that is about
  5 seconds, which is the time the client uses to reach the other world.
- **The buffer**: the cell under the arch. A cart that is not crossing parks there, as at any terminus.

### 5.2 Naming the other end
- The host (a member of the place, on the host's own machine or with operator rights) sets the arch's
  **destination**: one of the host's own contacts at Kin or Kith. The arch stores that contact's persona key in its
  block entity (`World.gates`, **`WorldSave` field 69**, names a person, **dropped by world export**).
- The arch shows the contact's pet name **only to a viewer who has that contact**; everyone else sees "A line to
  another world."
- **Both ends**: the line is open only if the destination host has an arch whose destination is this host (§5.4).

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
- A rider who came into a world on an invite link and is not that host's contact cannot come back by rail; the lamp
  is red for them and the invite link is their way in, as today.

Walking through the arch does nothing. Mobs, items and empty carts do nothing.

### 5.4 Arriving
The destination authority seats the arriving joiner in a fresh cart on the track 2 cells inside its matching arch,
rolling away from it at cart speed, with 15 seconds of the built spawn protection. If that track is blocked the
joiner is placed standing at the arch.

### 5.5 What is on the wire
- Offer payload (kind 20900, sealed, runtime key to runtime key): one appended optional field `arriving_from`.
- Answer payload (20901): refusal reason `NoLine` appended.
- `JoinRequest`: `arriving_from: Option<[u8;32]>` appended, so the authority can place the joiner. One
  `PROTOCOL_VERSION` bump. No relay sees any of it (it rides inside the existing sealed payloads and the direct
  connection), and no game traffic touches a relay.
- New client state: `Transit { from_world, prepared_join }`, cleared on arrival or failure.

### 5.6 Letters and visas (later slice, blocked)
For a rider who is **not** the destination host's contact:
- A **letter** is a claim signed by the destination host's runtime key (the built kind-27421 `sign_claim`
  primitive, verified through runtime key, attestation, persona): `{ traveller persona, host persona, world name,
  issued, expires (default 30 days), letter id }`. The traveller's client keeps it (`profile/letters.json`, 0600)
  and presents it inside the sealed offer. The host keeps `<world dir>/letters.json` (issued ids, revoked flag);
  revoking is local and immediate.
- A **visa rule** is the host's local list "I honour letters issued by these hosts" (contacts at Kin only), one hop,
  never further.
- This is the step up of B8. It ships only when §8's capability exists, and it is **off for everyone** until then.

### 5.7 Dedicated and public servers
A Gate's destination is a contact (a person who hosts). A line to a dedicated server (`axenstax://<operator npub>`)
is part of the letters slice, not v1. Whoever runs a public world is the operator and sets its admission; AxeNStax
runs no line, no station list and no index of worlds.

## 6. Red-line check

- **1, no directory**: there is no list of worlds, stations, Plans or libraries. A line exists only between two
  hosts who each built an end naming the other. Plan libraries are worlds people host. `refused-marks.txt` is a
  host's own file.
- **2, no operated servers or relays**: travel is the existing direct connection after the existing sealed
  rendezvous on the players' own relay lists. Plan bodies move between a joiner and the host they are joined to.
- **3, no central data**: names live in a world save on the operator's machine and are stripped by export; marks
  are unlinkable keys; secrets stay on the maker's device (0600); letters stay on the two machines concerned.
- **4, positioning**: the copy is travel and building ("a line to another world"), never friends, follows or feeds.
- **Grokster corollary**: the default is the safe one for everyone; there is no switch, flag, file or build that
  lifts B5 or B8. Raising happens only through the upstream capability (§8).

## 7. Safeguarding and family controls (B9, B12, B13)

### 7.1 Editions: what the record says, and the recommendation
A search of both repositories, the business plan, the identity projects and past session records found **no
recorded decision** for two releases (an 18+ build and an under-18 build). What is recorded, repeatedly, is one
neutral build with limits applied per capability, per identity and per server operator, and never collecting age.

This spec keeps that model and does **not** specify a second edition, for three reasons:
1. **A freely downloadable adult build is an off switch.** Any child can install it. The project's own rule is that
   sensitive features are gated at a real capability boundary, never by a mode or a disclaimer.
2. **It conflicts with "never collect age" in the other direction too**: choosing which build to offer someone means
   asking how old they are.
3. **Today's decision is one safe default for everyone** (B5).

If the owner does want two builds, the only form consistent with the red lines is the reverse of an adult edition:
a **locked family build** whose tightening settings (§7.3) are fixed at compile time and cannot be loosened in the
app at all, offered beside the ordinary build. That adds a build, not an off switch. It is listed as owner call 1
in the build plan and is not built unless chosen.

### 7.2 The capability resolver
One place decides what a signed-in player may do, replacing today's scattered flags over time.

```
enum Capability { NameTravels, TravelBeyondContacts, ChatAnyone, Sats }          // append-only
fn can(persona: &PublicKey, cap: Capability, ctx: &PolicyCtx) -> bool
```

- **Default deny**: with no proof, every capability is `false`, for every player, adult or child.
- **Three inputs, each of which can only narrow the one before it**: (a) a verified upstream grant (§8; none can
  exist today, so (a) is empty); (b) the device's Family lock (§7.3); (c) the operator's policy for this world.
  `can = granted(a) && !locked(b) && allowed(c)`.
- `PlayerSlot.charter_allows_sats` and `charter::comms_level` become thin readers of `can(.., Sats)` and
  `can(.., ChatAnyone)`, with identical behaviour to today (both false / `Approved`). The BRIDGE comments move to
  the resolver. No behaviour changes in this step; it is the seam the upstream grant plugs into.
- A unit test enumerates every `Capability` and asserts `can` is false with no grant; another asserts no code path
  outside the resolver's verifier can construct a grant (the grant type has a private constructor).

### 7.3 The Family lock (tightening only)
A grown-up with the device can **switch things off**. Nothing in it can switch a safeguard off or raise a ceiling.

- Settings, "Family" page, native only. Protected by a PIN set on first use (stored as a salted hash in
  `<data root>/profile/family.json`, 0600). All switches default to **allowed**, which is the game's ordinary safe
  default.

| Switch | Off means |
|---|---|
| Play in other people's worlds | every join entry point is disabled on this device |
| Host for others | "Host online" and LAN hosting are disabled |
| Railway travel | every lamp shows red on this device |
| Bring Plans in from files | "Open a Plan file" is disabled |
| Send Plans out to files | "Save to file" is disabled |
| World chat | the comms level is `Blocked` (the existing tightening file is folded into this) |
| Grown-up panel | the Tally panel cannot be switched on |

- **What it is and is not** (this wording goes on the page): "These switches lock things on this device. They can
  only turn things off. Anyone who can reinstall the game or use another device can get round them. For
  permissions that follow your child's identity, use your identity app's guardian controls."
- Forgetting the PIN: deleting `family.json` returns every switch to allowed, which is the safe default. There is
  no recovery flow and no bypass, because there is nothing unsafe to bypass to.
- The Grown-up panel checkbox moves onto this page (it is ungated today and "grown-up" is a label only).
- Site and guide copy describes exactly this and no more (red line 4): "a device lock for grown-ups", never
  "parental controls for your child's account".

### 7.4 Operator settings (for whoever hosts)
Collected on one hosting panel page and as documented flags: require sign-in (built), allow and block lists
(built), chat level (built), `standing_deeds`, `plans_from_outside`, `refused-marks.txt`, letters and visa rules
(when built). The operator doc states, as it does now for age gates, what is not yet enforced.

### 7.5 What the game tells a grown-up
A plain "For grown-ups" page in the player guide and in Settings: what leaves this device (nothing to AxeNStax;
your identity key to the hosts you join), what other players in a world can see (your name and identity key, as
today), what a Plan file contains (blocks and a mark, no name), what the Family lock does, and what it does not.

## 8. What is blocked upstream, and what ships without it

**Needed from the identity layer (Signet), as a general-purpose feature, never an AxeNStax-specific one**: a proof,
verifiable offline by a game, that a persona is an adult **or** that a guardian has granted a named permission to a
dependant's persona, scoped and revocable. Today the game can verify only a credential the persona signed about
itself, and the guardian-permission system ships only a schedule clause. The age-in-sign-in brief written in May
2026 was not found in the identity app's source.

| Feature | Without the capability | With it |
|---|---|---|
| Plans leaving a world | washed and marked, for everyone (ships) | an adult, or a child with a guardian's grant, may attach their name; past marks can be claimed publicly |
| Railway | contacts' worlds only (ships) | letters and one-hop visas |
| World chat above `Approved` | nobody (as today) | per grant |
| Sats | nobody (as today; and nothing in the game is convertible) | owner policy, separately |
| Family controls | the device lock (ships) | guardian permissions that follow the identity |

The engine side of the step up is §7.2's verifier: one function that checks a grant, behind a trait, with a
test-only implementation. The wire and file format of the grant is the upstream project's to define; this spec
deliberately does not invent one.

## 9. Tests

`an_exported_world_names_nobody` (the archive grep of §1), `no_production_plan_has_an_author`,
`the_tip_button_cannot_appear_for_a_marked_plan`, `a_plan_file_carries_blocks_and_a_mark_and_no_name_or_key` (write a
Plan named with a marker string, then grep the file bytes for it), `a_hand_edited_name_in_a_plan_file_is_blanked_on_read`,
`a_host_cannot_ride_out_from_under_their_guests`, `the_way_home_loads_the_world_the_rider_left`,
`a_bad_mark_is_dropped_not_refused`, `two_plans_by_one_maker_share_nothing_in_their_marks`,
`a_plan_from_outside_shows_a_generated_name`, `a_refused_mark_blocks_its_descendants`,
`a_wrong_marker_upload_is_closed_and_counted`, `anyone_admitted_can_take_a_copy_from_a_plaque`,
`a_joiner_can_auto_build_once_the_host_holds_the_body`, `nothing_in_the_inventory_crosses_a_gate`,
`the_lamp_is_red_for_a_rider_who_does_not_know_the_host`, `a_line_needs_an_arch_at_both_ends`,
`a_failed_crossing_lands_in_the_lobby_with_a_way_back`, `walking_through_the_arch_does_nothing`,
`every_capability_is_denied_without_a_grant`, `no_code_outside_the_verifier_can_make_a_grant`,
`the_family_lock_can_only_turn_things_off`, `deleting_the_family_file_returns_to_the_safe_default`,
`the_web_build_contains_no_plan_file_or_gate_code` (forbidden-symbol entries).

## 10. Known limits

- A host and its community always know who drew a Plan in their world (§3.7).
- A Plan drawn in single-player with no sign-in still gets a mark; its world records the local seat as maker.
- Washing covers Plans. A world archive given to someone else still shows whatever the world's builds show; export
  strips the keys and name tables (§1), not the buildings.
- The first railway reaches contacts' home-hosted worlds only, and only while that host is running.
- A crossing takes as long as a join does today; on a slow link the 16-cell run-up may not be enough and the lamp
  stays red until the answer arrives (a longer run-up helps, and is a thing a host can build).
- The Family lock is a device lock, with the limits stated on its own page.
