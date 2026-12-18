# Axe'n'Stax

## Build Prerequisites (Host)

```bash
sudo apt install libudev-dev   # Required by gilrs (gamepad support)
# rfd xdg-portal backend: requires xdg-desktop-portal at runtime (standard on
# any desktop Linux — nothing extra to install; GTK fallback NOT used).
```

Rust toolchain (stable) and `cargo` must be installed on the host. Builds run on the host, not the VM.

## Sibling repos

- `../AxeNStax-internal/` (private) — **legacy** feedback data (`feedback/log.jsonl`,
  `items/`, `board.json`, audio). Historically written by the now-removed voice
  server; may carry PII (Whisper transcripts + game context), so the repo is
  private and never mirrored to the public `AxeNStax` tree. The game has no
  feedback channel (web removed 2026-10-01, native 2026-11-01), so nothing new is
  written here.

## Spin Up

"Spin up" means build AND start all services. Two things to run:

### 1. Build the engine (HOST only)

```bash
cd <repo>/game/engine && CARGO_TARGET_DIR="$HOME/<workspace>/AxeNStax/build" cargo build --release
```

This puts the binary at `<repo>/build/release/axenstax-engine`,
which is what the docs site `/download` route serves
(`PROJECT_ROOT/build/release/axenstax-engine`, see `BUILD_DIR` in `tools/sites/docs/app.py`).
Use `cargo build` (not `run`) — `run` launches the engine, which is
interactive; we just want the binary written.

### 2. Start the sites (host)

The website was split into independent FastAPI apps on 2026-04-30 and has since
grown to **six locally-served sites**, mirroring the production split
(**`.com` = product, `.org` = project** — see `docs/` on the IA redesign).
`start-all.sh` is the source of truth for the port map:

| Site | Dir | Port | Production host | Role |
|------|-----|------|-----------------|------|
| **Game** | `tools/sites/game/` | `8094` | `play.axenstax.com` | PWA runtime — Signet auth, `/game`, WASM bundle (no feedback channel) |
| **Docs** | `tools/sites/docs/` | `8095` | `docs.axenstax.org` | Spec / project-management site — ADRs, roadmap, test sheets, native binary download |
| **Marketing** | `tools/sites/marketing/` | `8096` | `axenstax.com` | Public landing — CTAs to game and docs |
| **Wiki** | `tools/sites/wiki/` | `8097` | `wiki.axenstax.com` | Player guide |
| **Learn** | `tools/sites/learn/` | `8098` | `learn.axenstax.com` | Learn-journey lessons |
| **Project** | `tools/sites/project/` | `8099` | `axenstax.org` | Project home |

> **The game is `play.axenstax.com`, NOT `axenstax.app`.** That domain has no DNS
> record at all — it was the pre-cutover plan and never existed. `tools/sites/claim/`
> also deploys (`claim.axenstax.com`) but is **deliberately isolated** — never link
> to it. `deploy.yml`'s smoke-test block is the authoritative list of live hosts.

Bring them all up at once (six public sites, plus the isolated `claim` site):

```bash
<repo>/tools/sites/start-all.sh
```

Stop them all:

```bash
<repo>/tools/sites/stop-all.sh
```

Each site has its own `start.sh` if you want to run one in isolation. Each
script kills a stale `python app.py` on its port and refuses loudly if
something unrelated holds it. Logs land at
`/tmp/axenstax-{game,docs,marketing}.log`.

Inter-site URLs are picked up via `GAME_URL` / `DOCS_URL` / `MARKETING_URL`
env vars (defaults: `https://localhost:80{94,95,96}`) so the marketing site's
"Open the game" button and the docs home's "About" link point at the right
host in production by setting those once.

First-time setup (venv + deps) is handled by each `start.sh` automatically.
If `python3 -m venv` fails on this host (Debian/Ubuntu without `python3.12-venv`),
copy one working site venv into the others (e.g.
`for d in docs marketing wiki learn project; do cp -a tools/sites/game/.venv tools/sites/$d/.venv; done`).

> **The voice server / "Games Master" chat widget is REMOVED** (decommissioned
> 2026-06-23 — implementation `tools/voice-server/` deleted, widget already
> stripped from the sites). Do **not** spin it up, re-add it, or suggest it.
> **The game has NO feedback channel of any kind** (owner decisions: web removed
> 2026-10-01, native removed 2026-11-01 — no `/bug`, `/idea` or `/mailbox`, no
> tester unlock, no feedback worker or reader tooling). Do not re-add one. Also:
> our site apps do not log IPs — uvicorn `access_log=False`. History:
> `docs/foundations/2026-06-07-lobby-mailbox-feedback.md` and
> `docs/foundations/2026-10-01-feedback-status-board.md` (both RETIRED).

### Quick check

| Service | Local URL | Live URL |
|---------|-----------|----------|
| Game site | `https://localhost:8094` | `https://play.axenstax.com/game` |
| Docs site | `https://localhost:8095` | `https://docs.axenstax.org` |
| Marketing site | `https://localhost:8096` | `https://axenstax.com` |
| Wiki (player guide) | `https://localhost:8097` | `https://wiki.axenstax.com` |
| Native download | `https://localhost:8095/download` | `https://docs.axenstax.org/download` |

## Verification

`./check.sh` at repo root is the single regression gate. It runs (in order):
0. Version parity — `game/engine/Cargo.toml` and `tools/packaging/packager.toml` must carry the same `version` (cargo-packager names artefacts from the latter, and `/download/latest.json` reads the version off those names). Then the docs-site unit tests (`tools/sites/docs/test_*.py`, bare `python3`, no venv) — the `/download/latest.json` contract. Then the config lints (`tools/config_lints.py`, bare `python3`): the security fixes that live in Caddyfiles, workflows, Dockerfiles and requirement files (proxy body caps, the pinned deploy host key, version-and-hash pins, the retired zsync channel). Then **every other site's tests**, each in that site's own `tools/sites/<site>/.venv`: `game`, `marketing` and `claim` under pytest, `console` as plain scripts (its `check()` helpers set the exit status; pytest would pass them blindly). A missing venv or test dependency is a FAILURE that prints the exact fix (`(cd tools/sites/<site> && python3 -m venv .venv && .venv/bin/pip install -r requirements.txt [-r requirements-dev.txt])`), and a site that gains a `test_*.py` without being registered in `check.sh`'s `site_tests` list fails the gate. In a linked worktree (venvs are gitignored) it falls back to the main checkout's venv.
0b. Published Signet npm consumer checks (`node --test tools/sites/test-signet-login-package.mjs tools/sites/console/test-console-login.mjs`) — verifies exact package selection/integrity boundaries and the console SDK result handling without a live login.
1. `cargo clippy` on the engine, gated `-D warnings` (Phase 4b, 2026-07-06) — any warning or error fails the run.
2. `cargo build` on the engine.
3. `cargo test --lib` — runs every `#[cfg(test)]` module in the engine library (currently about 8,300 tests, counted by `#[test]` attributes, across pure-function units + `TestHost`-driven integration tests under `src/test_integration/`). Never `--bin`: the bin is a thin shim, so it runs zero tests and still passes.
4. `trunk build` for the WASM bundle.
5. Bundle size — brotli-compressed total measured against a 5 MiB **target** (owner, 2026-11-08: keep the web build as light as possible; over the target warns, never fails). Origin: the PWA alpha spec’s first-load and Chromebook parse-time goal.
6. With `--smoke`: Playwright smoke test against a running website. Confirms `/`, `/game`, WASM asset, JS loader all serve correctly. Saves a screenshot to `tools/smoke/out/play-landing.png`.

Flags: `--release` uses the release profile (slower, matches CI). `--smoke` requires the website running on `:8094`.

**CI (manual only).** `.github/workflows/check.yml` runs `./check.sh` on an `ubuntu-latest` runner (system `python3` venvs for the sites, trunk and cargo-deny as sha256-verified prebuilt binaries, same action pins as the other workflows). It is `workflow_dispatch` only (Actions -> Check -> Run workflow): the owner decides when to spend Actions minutes on pushes/PRs, and a commented-out `push`/`pull_request` block in the file is the one-line switch. Until then, green `./check.sh` on your machine is still the bar. Bumping the trunk or cargo-deny pin means updating the workflow AND (for cargo-deny) the hint in `check.sh`.

First-time setup: `(cd tools/smoke && npm install && npx playwright install chromium)`.

### Testing

- **Pure-function unit tests**: `#[cfg(test)] mod tests` at the bottom of each source module (see `chunk.rs`, `spawning.rs`, `falling_blocks.rs`, `combat.rs`, `mob_ai.rs`, `save.rs`, `protocol.rs`, …). These assert real invariants on extracted free functions — not placeholders.
- **Integration tests**: `src/test_integration/{handshake,mobs,blocks,physics,smoke}.rs`, all gated `#[cfg(test)]`. They drive `TestHost` (in `src/test_harness.rs`), a synchronous wrapper around `GameServer` with no transport thread — fast, deterministic.
- **Adding a new integration test**: either extend `TestHost` in `src/test_harness.rs` with a new helper, or drop a file in `src/test_integration/` and register it in `src/test_integration/mod.rs`. Both are reached by `cargo test --lib` (which `check.sh` runs).
- The engine is a library (`src/lib.rs`, `rlib` + `cdylib` for Android) plus a thin bin shim (`src/main.rs`). The tests still live inside the crate rather than under `tests/*.rs`; they could move out mechanically now that a lib target exists.

### Authoring Trials (Explorer Challenges)

To add a new Trial, follow **`docs/authoring/trials.md`** — the annotated JSON
schema, the ordered "6 places to touch" checklist (a trial is a JSON file plus
scattered Rust registrations), the event palette, valid mob/block/kit names, and
a worked example + copy-paste skeleton (`game/engine/assets/scenarios/_skeleton.example.json`).
The `trials_lint` module (`src/test_integration/trials_lint.rs`, run by `check.sh`)
turns every silent-failure mode into a loud test failure — an objective listening
for an unfired event, a `Sequence`/`Checklist` leaf that isn't an `Action`, an
arena that doesn't provide the objective's species, an unrecognised (typo'd) JSON
field, or a money/earning word on any text surface. After authoring, `cargo test
--lib trials_lint` must be green; its failure messages name the
exact fix. Designed so a weaker model can author a correct trial.

## Project Posture

**Moonshot. Go big or go home. Full custom build.**

## Regulatory Red Lines — NEVER cross (load-bearing, every session)

**The whole compliance strategy rests on one principle: these laws (US KIDS Act,
US state laws, UK OSA, AU under-16 ban, COPPA) regulate *the operated service and
whoever controls access to it* — NOT the software. AxeNStax ships neutral,
self-hostable software; the operator/parent runs the service and is the regulated
party. It is FINE to build software that lets others self-host and run their own
groups; it is NOT fine to build anything that makes AxeNStax the operator/platform.
"Free" is never the dividing line — *operating the channel* is.** Full analysis +
current-build audit: internal repo, `docs/research/2026-07-01-kids-act-regulated-party-and-private-groups.md`.

**Before building or changing ANYTHING touching networking, discovery, identity,
hosting, data, or public copy, check it against these four lines. Crossing any one
turns AxeNStax from a software vendor into the regulated platform.**

1. **No public directory that AxeNStax operates which discovers/lists player-run
   servers/worlds/groups.** Discovery must stay LAN-local, decentralized **opt-in**
   Nostr announce (self-published by the operator, `--announce` never automatic),
   or direct-address. Any roadmap browser/matchmaking stays **opt-in +
   default-unlisted + child-safe**. A central browsable index = crossing the line.
2. **AxeNStax operates no game servers or the relays that carry a group's traffic.**
   Game worlds are self-hosted (direct QUIC/WebSocket); multiplayer does NOT run
   over Nostr. `relay.trotters.cc` is ours and is **no longer an AxeNStax-chosen default
   in the native app** (2026-10-02; caveat: mySignet itself may name trotters
   as the contacts grant relay): sign-in, contacts pairing, online play, Server Card discovery and
   the updater use the player's own "Your relays" list (default
   `server_resolve::PUBLIC_DEFAULT_RELAYS`). Players may add trotters
   themselves; it must NEVER carry a group's game traffic, presence, or in-game
   chat. No AxeNStax-hosted game/cloud fleet for others' groups.
3. **No central collection of kids' data.** Web taster stays anonymous/local (no
   login, cookies, analytics, or age data). Native Stash stays BYO-key /
   non-custodial / ciphertext-only. The game has no feedback channel.
   **Never affirmatively collect age** as raw data (age = a boolean from third-party
   Signet, never a DOB to our server). No kid PII to an AxeNStax-operated server.
4. **Never position/market the product as a "social network / kids' social media /
   chat platform."** Lead sovereignty / ownership / building. "Play with friends" =
   co-building, not social networking. Marketing claims must never run ahead of
   built capability (a safety claim ahead of the code is the FTC "unfair/deceptive"
   hook — e.g. don't advertise parental controls that aren't shipped).

**Corollary (Grokster): facilitate, never induce.** Shipping neutral, documented,
self-hostable software is protected. Do NOT build an induce-the-bypass path — a
"dev mode" or a disclaimer that is really a how-to for turning safety off. Sensitive
features (comms, etc.) are gated at a real **capability/age boundary** (Signet), not
disclaimed. Enabling others to self-host = fine; nudging them to strip safety = not.

## Rules

- **Do NOT build anything unless explicitly asked.** No code, no scaffolding, no implementations unless the user says to build it. Research, planning, and docs are fine.

## Team

- **Staxolottle** — Dev, tech stack, architecture, business decisions. The one who says "build it" when it's time.
- **The tester** — Minecraft gameplay expert, vibe coder, builder of blocks. Knows the game inside out — mechanics, feel, what makes it fun. Will often be chatting directly.
- You'll likely be able to tell who's talking from context and tone. When in doubt, ask.

## Project Overview

Open-source, massively scalable voxel sandbox platform — custom engine, custom client, custom server. Sovereignty-first: players own their identity, worlds and creations, and the whole stack is self-hostable. The game is a two-act world: survival is act one, and act two is making places come alive (the Living World). **Proof of Play** is an educational proof-of-work mechanic: today an HMAC-SHA256 decides where Satori veins are (see the Proof of Play bullet below for exactly what is built). It is not turned into sats: the work-meter was retired on 2026-11-08 (owner). Bitcoin stays an optional operator layer, and nothing in the game is convertible. Never describe or market it as "earn Bitcoin" (UK FCA financial-promotion risk; see red lines).

No existing engine (Luanti, Veloren, etc.) can deliver this vision without becoming the ceiling. See `docs/architecture/ADR-001-full-custom-engine.md`.

## Key Architecture Decisions

- **Engine**: Full custom build — own the entire stack, no inherited ceilings
- **Payments**: LNbits as integration hub, Lightning Network for micropayments
- **Scaling**: Shard-based (many independent world instances), not single mega-world
- **Orchestration**: ~~Kubernetes + Agones fleet~~ **RETIRED** — an AxeNStax-operated fleet for others' groups crosses red line 2. Worlds are self-hosted (single binary or the operator's own Docker).
- **Textures**: 16x16 default, resolution-agnostic renderer
- **Proof of Play (as built)**: the game has one HMAC-SHA256 path, and it is the Satori gem vein. A strike hashes only when it breaks a natural (not player-placed) pure-deepslate block below the depth gate with a Diamond or better pickaxe: `break_drops::satori_drop` (called from `break_drops::break_yield`) runs `proof_of_play::block_is_vein_member` and `proof_of_play::proof_hash` against a per-world secret. A Satori is a chance drop and a gem, not a sat: it has no sats value anywhere (`economy::is_chance_drop`) and trades by Barter only. The first Satori in a world plays the Genesis Block sound (`maybe_claim_genesis_block`, then `audio.play_genesis_block`, in `game_loop.rs`). **Not built:** hashing every strike (grass, dirt and plain stone run no hash), a hash readout in the HUD (no HUD code shows a hash), and hash-driven rare drops on plain stone (they are seeded by tick and cell, `break_drops::drop_seed`). Visible ore blocks (coal/iron/diamond — Wave 13) are Minecraft-style guaranteed drops with the correct tool. **Retired 2026-11-08 (owner):** the deterministic work-meter. It was never built and will not be; proof-of-play effort is not turned into sats (details and history in Spec 06). Bitcoin stays an optional operator layer on Bitcoin-enabled servers. The player is **not** a Bitcoin miner. Anti-X-ray = (a) architectural defence at the reward layer (`server_secret` never leaves the server — this part is live) + (b) chunk-stream obfuscation that replaces buried ore with stone in the data sent to the client; exposed ore in cave walls stays visible. **(b) is built + unit-tested but not wired** (`game/engine/src/anti_xray.rs`, `#![allow(dead_code)]`). Real chunk streaming to joiners now exists (the B2a chunk push), but (b) is still not applied to it: its seam is `chunk_push::build_chunk_packets`, pending an owner decision, because it only hides anything once the seed stops shipping to joiners (they regenerate natural ore from it). Don't describe (b) as active protection. Full design: `docs/foundations/2026-05-12-proof-of-play-clarification.md`.
- **Living World (as built)**: the game is a two-act world. Tier 1 shipped as v0.2.30 and Tier 2 as v0.2.31 (specs: `docs/superpowers/specs/2026-11-08-living-world-tier1.md` and `2026-11-09-living-world-tier2.md`; the rules at a glance are Spec 05 §16). Modules in `game/engine/src`: `bloom/` (how alive each chunk-column region is: a life term from blocks and wildlife, a people term from co-presence, Feasts, Commons, shared building, lived days and a tended shelf; it eases slowly down and quickly up, and drives colour, birdsong, pollen, fireflies and sway), `feast.rs` (one rule for a Feast Table: share a food stack of four or more among nearby players and villagers, once a day per column), `commons.rs` (the Commons Stone's 33 x 33 footprint), `authorship.rs` (who placed a block, kept on the owner's machine; in a Commons, in Survival, only the author may break it), `use_record.rs` and `path_wear.rs` (lived days, nights slept, and 24 footfalls on grass make a Worn Path), `blight.rs` (a field of 64 or more crops, 90% one kind, can blight), `shelf.rs` (the Commons Shelf, a lockless shared chest whose fill and looted state bloom reads), `site_board.rs` and `crew_mood.rs` (a Site Board's picked jobs, no free text, and presentation-only villager moods), `succession.rs` (a joiner's Plot passes to the village after 60 real days away), `plan_builds.rs` (Plan lineage and build counts on the plaque), `region_people.rs` (counts the authority tells a joiner), `tally.rs` and `tally_ui.rs` (the grown-up Tally), `place_trial.rs` (the Grey Quarry, the one act-two trial). Current numbers: block ids run to 392 (Feast Table 373 to Site Board 379, then the hand Lantern 380, from Tier 3 the Hearth 381, the Sawmill 382, the Stone Mill 383 and the Bloomery 384, then main 0.2.42's Cobbled Deepslate 385, then Tier 3's Gate Arch 386, Signal Lamp 387, Gas Works 388 and the Great Works blocks 389 to 392: the Foundation Stone, the Keystone, the Work Plaque and the Ribbon), save format 89 (70 `WorldSave` fields plus layout revision 19, one bump for two unreleased lanes: a version-3 Plan's block-state bytes from `tier3-plan-facing`, and Tier 3 books' `SavedSlot::Book`, material 170 and field 70 `sign_writers`; 87 was 69 fields plus revision 18, the blimp pet row; footer 85 was written by none, and footer 88 (69 fields, revision 19) only by `tier3-plan-facing`'s unreleased commits, still opened), protocol 113 on journey-spec (Tier 3 S9's Great Works, built as 111 on `tier3-s9`, merged above S8g-2's rope at 112, itself above S6b-1's packet 81 `PlanBody` and `ItemAction::PlanCopy` at 111), protocol 114 on `tier3-s6b2` (S6b-2: packet 86 `PlanUpload`, `ItemAction::PlanBuild` 19, `ItemNote` 42 to 45, packet 81's `MarkedHead`), protocol 115 on `tier3-s8b` (S8b, the blimp: `EntityKind::Blimp` 40, `ItemAction::PlaceBlimp` 20, material 169 the Blimp Envelope), protocol 116 on journey-spec (S17, the room notice: `ChatDeliverPacket.room_shared`, so every player is told while the world's chat is shared with a KithMoot room), and protocol 117 on journey-spec (guardian copy GC-2, the name mark: `InputPacket.chat_copied`, `ChatDeliverPacket.from_copied`, `PlayerEventType::ChatCopied`), and protocol 118 on journey-spec (Tier 3 S12d, joiners ride out: `GateStatePacket.salt`, `ArchView.dest_tag`, trailing `JoinRequestPacket.arriving_from`; the protocol of 0.5.0), and protocol 119 on the Tier 3 integration branch (one bump for two lanes: Plans carry block state, a version-3 `PlanData` appends one state byte per cell after its mark, `plan_meta.rs`, see Open Plans; and Tier 3 books, `item_kind::BOOK` 6, a body-less stand-in for a book on the wire, material 170 the Book, `PushedEntity::Sign.player`). **Protocol 120** combines the Plan and book changes with Hearth cues for stocked machines and waiting at full capacity (packet 82), Auto Stop offers (packet 65) and `ItemAction::PlanStop` (21). Tier 3 S1 (the turn), S2 (standing), S3 (the Works and free materials), S4 (freedom from fear), S5 (the Bloomery) and S6a (Open Plans for local seats, below) shipped in 0.4.0 (protocol 117), with S6b, S8b, S8g, S9, S10a, S11, S12a and S17; S12b to S12f, S13, S14 and the save guard are on journey-spec for 0.5.0 (protocol 118, save 87, no new block). A lively Hamlet or above gives quiet nights, and a death there keeps the bag and off-hand and tries the Hearth first. Powered Sawmills and Stone Mills support Wood and Stone capacity. Plentiful materials can make a placement cost nothing, and chunk records retain that provenance. Spec: `docs/superpowers/specs/2026-11-15-living-world-tier3-the-turn.md`. In the turn and standing rules, a world made with a pace (Sprint, Steady or Saga, fixed at creation in `WorldMeta.pace`; 0, no turn, for older, Creative, flat, Workshop and trial worlds) holds **Places**, saved in `WorldSave` field 64. Placing a Hearth (block 381, 8 cobblestone round a campfire) founds a Place over the 9 x 9 chunk columns round it, and each worldgen village becomes one. `places/` and `SimSystem::Places` (the authority's `places_phase`, on every path, every 20th tick) measure each active Place's Life, recount its Food and step it Short, Turning, Plentiful. Food Plentiful makes a Camp and gives **freedom from hunger** to everyone standing in it, whoever they are (`boons_at`: food fills ceil(1.5x), hunger every 1,200 ticks, healing every 40). A joiner hears of Places by packet 80 `PlaceState` (names nobody) and opens a Hearth window by packet 82 `HearthView` (Use on the Hearth). **Standing (S2):** each Place keeps its members (the founder, and anyone who has done `standing_deeds` different kinds of deed there, default 2, set 1 to 4 by the operator with `--standing-deeds` or `AXENSTAX_STANDING_DEEDS`; judged once a day at the day mark; a member's Welcome makes it one fewer). Inside a place, in Survival, a guest may place blocks but may not break, harvest, blast or burn a block another player placed; people of the place may (`places::protect`), and a keg or a flame lit by hand by a person of the place is the only blast or fire that clears player-built blocks there. Pistons and falls now carry a block's author. Protocol 103 added `ItemAction::Hearth` (the Welcome). Bloom colour stays presentation and is not what the authority reads. **Great Works (Tier 3 S9, merged into journey-spec at protocol 113 (built as 111 on `tier3-s9`), field 69, blocks 389 to 392):** a Town raises the Lighthouse (id 1, wider quiet nights) or, since S12b, the Station (id 2, `assets/works/station.json`: its `Junction` gift lets its place run 4 more working Gate arches, 2 for a lesser Station, `gates::working_arches`; no save or wire change) in stages from a Cornerstone (`works/`, `SimSystem::Works`); its plaque names who helped by deed, never with a number, and field 69 holds keys, not names; joiners lay cells, hold the Raise, thank, hang Ribbons, leave garlands (packet 85, `ItemAction::Work`) and, since protocol 121, a signed-in joiner places a Cornerstone and sets a Keystone, and one of the place's people chooses a Work and (in Mirror) starts a stage build, on a lending host or a dedicated server with no founder there (`hosted_server/works_stone.rs`, `works_edit.rs`); a keyless joiner does none of these; the beam is not drawn. Spec W §8, `docs/authoring/works.md`. **Hard lines:** (1) the turn belongs to a place, never a person: no turn score, contribution count or rank (the host keeps working figures only to judge a deed; never shown or sent, dropped on export); (2) standing is a yes or no per place, shown only as names, never a number, and never leaves the world; (3) nothing is convertible: no freedom, stage or standing is traded, sold or turned into anything; (4) the Hearth is the authority on a place's state, so a client's bloom colour is only its own impression and a quiet place gives nothing whatever colour it shows; (5) adult figures stay behind the Grown-up panel (F3, off by default) and stay about the world. Also: no per-child score; the child's dashboard is the world itself; player copy never calls a place "safe" or says it cannot be harmed (say "quiet nights", and what a place protects).
- **Books and signs are chat (Tier 3 books, on `tier3-books`, protocol 119, save 89, both shared with block state)**: a Book (material 170, 3 Papyrus Sheets over 1 Leather) with a Feather and an Ink Sac (or Black Dye) makes a Book and Quill (`Item::Book(BookData)`, `book.rs`): 20 pages of 256 characters, one writer (the first persona to write), signed with a title into a read-only Written Book. Writing a sign or a book goes through one gate (`writing.rs`): `chat_rules::send_refusal_now`, the typed-chat resolver ("Writing is off on this computer."), and never a joined seat ("Signs and books are written on the host's own screen."); a screen at `Blocked` sees no words another player wrote ("Writing from other players is hidden."), and at `Approved` only a writer its typed chat would hear (a writer not on record is hidden at both). Gate and reader are rechecked every 20 ticks while an editor is open; drafts are private until Done or Sign publishes them (`book_ui::publish`, `sign_ui::publish_sign`), and a changed gate, seat set or persona drops them. On a `Blocked` screen Plan names show as "Plan" and cannot be typed (`display_text::plan_name`, `writing::typed_name`). A sign's writer is `WorldSave` field 70 (`sign_writers`), never sent (a joiner learns player-or-game). An export, an import and a live handover wash every writer key (`world_export::book_writers`; the checkpoint refuses one that names a writer), and the web build's shares strip its unrecorded writing (`world_archive::strip_for_web_share`). Guardian copy (GC-1) copies writing when it is published (`guardian_copy::written_line`), split into bodies that fit the encryption (`copy_bodies`). A pack projects a book as its stand-in. A book's pages never cross the wire: `item_kind::BOOK` is a body-less stand-in, books stay with their holder in shared containers and on the floor for joiners (the Plan pattern). Never call books or signs chat, messaging or social in player copy. Spec 05 "Books", world-chat foundation §3.7, Spec 08 §9.7.1; player page `docs/player-guide/books-and-signs.md`.
- **Open Plans (Tier 3 S6a on `tier3-s6`; S6b-1; S6b-2 on `tier3-s6b2`)**: the world keeps a **washed** copy of the Plan behind every Architect Plaque (no typed text and no person: a two-word name from the design hash, no author, the default licence, never a Master), and a **local seat** (standalone, a host's own seats, split-screen, seat 0 of the web build) may take a copy from the plaque's window for **1 Blueprint Paper** (free in Creative and where Wood is free at the plaque's cell, `places::copy_is_free`). Modules in `game/engine/src`: `plan_wash.rs` (`washed`, `design_hash`, soundness), `plan_keep.rs` (`PlanKeep`, roles `Keeps` / `Off` / `Asleep`, `bind`, `sweep`, admission `would_fit` with the 12 MiB share), `plan_keep_save.rs` (`WorldSave` field 65 `plan_keep`, the migration, `wash`, the export pass), `plan_copy.rs` (`quote`, `take_local`, `CopyRefusal`), `plaque_game.rs` (the window driver). The engine never offers, copies, exports or hands over a kept body it has not checked, and never writes an identity into field 65 itself: every insert goes through `plan_keep::bind`'s keepable check, `install_built`'s wash, or `restore` after the wash (run at every world open, archive import, handover receive and the personal-record write at open); export refuses a kept body that names an author. Known limits: bytes already at rest in a `world.dat` stay until the engine's next successful save of that world, and the console moves files byte for byte; a kept body's 32-byte lineage hashes are kept by the wash (S11 rebuilds chain hashes on admission). Field 65 is new in S6a, so no released build holds one. **S6b-1 (branch `tier3-s6b1`, protocol 111):** a joined seat 0 in the Mirror mode can take an **unmarked** copy (the canonical copy: lineage rebuilt from its own design hash, priced by the host), read over packet 81 `PlanBody` with a two-chunk credit window and taken by `ItemAction::PlanCopy` (17) against a one-use offer (`hosted_server/plan_body.rs`, `hosted_server/plan_take.rs`, `plan_copy_client.rs`, `plan_take_client.rs`; Spec 04 §4.2j); a Strict seat cannot (it is still shown "Copies are taken on the host's own screen for now."). **S6b-2 (built on branch `tier3-s6b2`, protocol 114, awaiting merge):** a signed-in joined Mirror seat may **auto-build** a Plan in the host's world: the panel uploads the body in file form over packet 86 `PlanUpload` (Head/Chunk/Cancel up, Ack/Ready/None/Taken down; caps per seat and host, three strikes close a seat's uploads, 4 MiB of retained bytes a host), the host judges it and quotes rows as a digest, and `ItemAction::PlanBuild` (19) commits against that one-use offer: the materials are taken at the press (raw copy first, `WindowEvent::LockMaterials` for the client; `NeedsMaterials` while a waiting event, a waiting `Grant` or a waiting whole-window install would be starved), at most `BUILDS_PER_KEY` (2) builds a key, a guest is refused (`SignInToBuild`), a Strict seat is refused `NotHere` ("Use Guided."). At an ordinary chest the local or signed-in Mirror starter can **Stop** an unfinished ordinary auto-build when its whole unused paid lock fits (Spec 05 §16.13). Otherwise the unused lock spills at the anchor on normal completion (an unpicked spill is gone when the world closes), and a Plot claimed later skips cells into the leftovers. A joined capture can **credit its maker** (`capture_and_take`, the Capture upload, `merge_mark_row`, `credit_maker`, never overwriting a maker), and a joined copy of a marked Plan is a **marked** copy (packet 81 `MarkedHead`, `plan_copy::joined_copy`, the receiver's explicit file-form check). Modules: `plan_upload_wire.rs`, `hosted_server/plan_upload.rs`, `plan_upload_serve.rs`, `plan_build.rs`, `plan_upload_client.rs`, `plan_build_client.rs`, `plan_build_panel.rs`; Spec 04 §4.2k, Spec 08 §9.0.4. **Block state (on `tier3-plan-facing`, protocol 119, save 89 merged with the books; 88 alone):** a Plan cell carries its block's state (`CapturedCell::meta`, what `plan_meta::kept` keeps of the meta byte: facings, a stair's or door's half, a door's hinge, a torch's wall), encoded only in a version-3 Plan (`plan::META_PLAN_VERSION`, after the mark, one byte a cell) so a Plan with none encodes and hashes as before; the turns rotate it (`plan_meta::rotate`), the stamp writes it and a door's top half or a bed's head with the first cell (one door item, one door), the ghost and guide draw each block's own shape, and soundness refuses running state. Spec 02 §8 "Block state in a Plan". Copies, auto-build and capture credit are Mirror-only; the second and later joined split-screen seats still take nothing. The licence is no longer shown or chosen anywhere (`PlanLicense` stays in the data). Specs: Spec 02 (field 65), Spec 05 §16.13, `docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md` §2 and §10, the build plan's S6 "As built (S6a)". Player page: `docs/player-guide/plan-copies.md`.
- **The railway between worlds (as built)**: a crafted **Gate Arch** (block 386) over a 16-cell straight run-up (`gates::RUN_UP_CELLS`) with a **Signal Lamp** (387) joins a host's world to a Kin/Kith contact's hosted world; a cart ridden into the working arch saves the world and makes an ordinary contact join (`via_gate`) to the far host. `WorldSave` field 68 `gates`; packets 83 `GateState` and 84 `GateEntered`. One working arch per world (lowest line ordinal). S12a (one arch, one line) shipped in 0.4.0. On journey-spec for 0.5.0: **S12b** the Station (Great Work id 2, `Junction` gift: 4 more working arches in its place, 2 for a lesser Station, while it stands and the place is alive); **S12c** arrivals in a cart two cells out on the run-up (`gates::spawn_arrival_cart`, `ARRIVAL_RUN_UP_CELL`) at both ends, and the way home kept on disk per persona (`profile/personas/<npub hex>/home_lines.json`, `home_lines.rs`, 0600, at most 32 rows, only for a world whose meta records the rider as owner); **S12d** joiners ride out (protocol 118: a per-connection salt and a salted destination tag the joiner tests against its own Kin/Kith rows, `arriving_from` on the far join; a joiner's Transit has no home world and no Go back); **S12e** arrival carts reused (an empty, unridden, unladen cart the Gate sent out this session, or one parked on the buffer that rolled in from the run-up) and a home-line row whose crossing never landed (`unlanded_since`) is no way home and expires after an hour (`home_lines::UNLANDED_SECS`); **S12f** a GPU harness test of a joiner riding on across three worlds. **S13 letters** (`letters.rs`): a host-side 30-day pass (`LETTER_DAYS`) into one world for one non-contact, `<world dir>/letters.json` (0600, at most 64 rows, never exported, forked or sent), written from the arch window only with the host persona's `TravelBeyondContacts` grant (so never on a machine with no admin); a holder is admitted at the online door and counts on the line list; a running host re-reads it every 15 s. **S14 names that travel** (`plan_name.rs`): "Save to file with my name" signs a kind-27425 statement on the play pairing (the maker only, `NameTravels` grant, 120 s on the phone), written as `.axeplan` version 2 (v1 plus the statement, at most 2,048 bytes); a Drafting Table's file open shows "Drawn by <name>." from the reader's own book or a short npub, and drops a bad statement rather than refusing the file. No protocol or save change for S12b, S12c, S12e, S13 or S14. **Not built:** visas, the traveller's letters file, the Keep arch, a line to or from a dedicated server or `--no-lend` host, a non-contact riding out. No join proves who is hosting (the railway is a contact join; do not claim host proof). Spec B §5 and §5.6, §3.4 "As built (S14)"; Spec 04; player page `docs/player-guide/the-railway.md`.
- **Wallet**: Noncustodial Lightning wallet built into PWA, derived from Nostr 12-word seed
- **Identity**: Nostr (Signet persona) address per player. Parent/guardian relationships belong to Signet, not to engine code: the engine has no parent or child account model, only the local `PlayerSlot.charter_allows_sats` flag and the tightening-only comms policy file (see known debt)
- **Not a money transmitter**: Platform never touches funds — critical policy constraint
- **Development**: AI-driven development from specification documents

## Key Patterns

### Sign-in (as built)

The **web build is an anonymous, login-free offline taster**: `tools/sites/game/` has
no `/auth/*` routes, sets no cookie, and `static/vendor/signet-login.iife.js` is
gone (`tools/sites/game/test_no_login.py` pins this; web has no multiplayer, cloud
save or feedback channel). The old `signet-login` SDK cutover docs under
`docs/integrations/signet/` are historical.

**Native** sign-in is a NIP-46 / `nostrconnect` pairing driven by
`game/engine/src/native_signin.rs` (QR shown in the lobby; relays come from the
player's own "Your relays" list). Join-time identity (kind-21236 auth event,
kind-31000 handle credential) is covered under the Phase 4 entry in "Resolved
technical debt" below and in Spec 04 §1.8 / Spec 08 §9.0.1.

**The machine admin (native, Tier 3 S10a).** An install has zero or more admins:
personas that signed a claim. Spec: `docs/superpowers/specs/2026-11-15-between-worlds-and-safeguarding.md`
§7.3 to §7.6; Spec 08 §9.7. What is built:

- **Records, not a PIN.** `admin.rs` holds signed records (kind 27424, never 30420,
  never published): claim, add and remove admin, grant, revoke, approve, limits,
  the approval switch, "admins I know", and `chat-copy` (guardian copy, GC-1: a player's chat copied to an
  admin's key by NIP-17 over the admin's relays; the child sees "A grown-up can read your chat, signs and books." and every
  other player a name mark, protocol 117; `capability::chat_copy`, `guardian_copy.rs`). They live in `profile/admin.json` and
  `profile/grants.json` (admin.json version 2, grants.json version 3, rows `{seq, event}`,
  folded in the order they were accepted; a version-2 grants file is refused and the
  household restricted, with no migration); a whole-computer record at `/etc/axenstax/admin.json` (Linux,
  `%ProgramData%` read from the environment on Windows) is read first. There is a
  reader and no writer. Each record carries a commitment to the install id
  (HMAC-SHA256 of the id with "axenstax-household-v1"), never the id itself.
  Any file that cannot be read means a locked or restricted household: nobody is
  an admin and every limit is on (fail closed). `capability.rs` is the one
  resolver: `can()`, `allowed()`, `approved()`. Default deny; `Sats` is a reserved
  slot with no line, no grant and no request; `ChatAnyone` has no admin line yet.
- **Two pairings, kept apart.** The player's pairing asks the signer, by name on
  the QR code, for kinds 21236 and 30420 only, and since Tier 3 S14 also 27425 (a
  maker's signed name on a Plan file, `plan_name.rs`, `.axeplan` version 2, written
  only with `NameTravels`; a session paired before S14 restores with its old list). The permissions pairing (its own
  session file `profile/admin_session.json`, app name "Axe'n'Stax permissions")
  asks for 27424 only. The vendored `signet-nip46-client` refuses to sign a kind
  outside its session's list (`SignScope`). A pasted `bunker://` address cannot
  carry the list, so the permissions pairing is QR only, and on an administered
  machine so is player sign-in.
- **Who gets in** (`persona_gate.rs`). On an administered machine a new persona
  needs an admin's yes before anything is written; a fresh sign-in and a restore
  both end with the signer answering a local challenge (kind 21236, audience
  `axenstax-local-signin`, which the join verifier refuses). An "ask on my phone
  each time" admin is never restored. The household is watched every 500 ms: a
  revoke, or a first claim by someone else, signs the persona out.
- **Per-persona stores** (`persona_store.rs`): contacts mirror, Keeps and My
  Servers live in `profile/personas/<npub hex>/`; the old Signet contacts grant is
  never migrated, and its blocks are carried as a machine-wide block list.
- **Limits and chat** (`join_rules.rs`, `chat_rules.rs`, `look_alike.rs`): the two
  play limits hold at every join arm and host action, PlansOut at both file
  exports, typed chat at send and receive, the Grown-up panel at its draw site. A
  revoke ends a visit in progress and closes a hosted world. Railway, Plans in
  and guests are stored only; S11, S12 and S15 read them. A name that
  matches a known one under another key gets "A different person from the ..."
  on the friends column, join toast, in-world inspector, delivered chat and
  operator roster (the approval prompt and admin page reuse the same lines when
  they draw them).
- **Known limits, stated plainly.** No join proves who is hosting yet (that is
  the separate "join proof" project): a room code, an unpinned address and a Keep
  are refused for a non-admin on an administered machine and unchanged elsewhere.
  Someone who can write the profile folder can restore an older `grants.json`,
  delete rows from it or edit a session file. The whole-computer record protects
  only who the admins are: grants, approvals, limits, revokes and the chat copy
  are always read from the profile folder, so it does not protect those (Spec 08
  §9.7.2). A modified build ignores all of it.

### Online play by contact (native)

A host binds one UDP socket, gathers reachability candidates on it (LAN, IPv6,
UPnP via `igd-next`, STUN), and hands that socket to quinn. A joiner picks a
**contact** — a Signet persona npub — and the two exchange an encrypted
offer/answer over public Nostr relays (kinds 20900/20901, NIP-44, signed by a
per-install **runtime key** the persona attested once with `role=player`), punch
through their routers, and connect **directly**. The QUIC join handshake and
`PROTOCOL_VERSION` are unchanged. Admission is "in my contacts at Kin or Kith,
or the one persona my invite bearer has let in" (this hosted world only, no contact
row), or (Tier 3 S13) a persona holding one of this world's open letters
(`letters.rs`, `<world dir>/letters.json`: a host-side 30-day pass, no signature,
written from the arch window with `TravelBeyondContacts`; a holder also counts on
the Gate's line list); everyone else gets silence. Relays carry
setup only and never game traffic. Modules: `invite.rs`, `runtime_identity.rs`,
`online_admission.rs`, `rendezvous/`, `nat/`, `online_host.rs`,
`online_join.rs`, `friends_ui.rs`. Spec:
`docs/superpowers/specs/2026-09-06-online-play-by-contact-design.md`, Spec 04
§1.9. Native only — the web build carries none of it, and
`tools/smoke/forbidden-symbol.mjs` proves that. Regulatory framing: this is
software the two players run themselves, never an AxeNStax-operated service —
see the red lines above and Spec 04 §1.9's "supersedes §1.7" note.

**Doors and joins without host proof (S10a, `join_rules.rs`).** On every machine:
a host's room-code or invite door admits only a persona in the host's book, and at
the `Ready` step of a contact or invite join the verified host persona must be in
the joiner's book and must be the one the joiner picked (a world handover that
moved the world is the one exception). **On an administered machine only:** a
non-admin player also needs the admin's yes per contact ("New contacts need my
yes" is itself a signed record, on by default); an invite to a non-admin host
admits only a persona an admin approved; a pinned dedicated server and a join
continued after a handover are book-checked; a join with no proven host (room
code, unpinned address, Keep) is refused; the host's LAN door admits nobody where
`LanPlay` is off (the room is still announced); and the two play limits hold at
every join arm and host action. On a machine with no admin an unpinned address,
room code and Keep join as before. **No join proves who is hosting yet**: nothing
checks the live host beyond the persona the engine already verifies. Do not claim
host proof anywhere.

## Project Structure

```
docs/
  vision/          — Core vision, platform overview, design philosophy
  architecture/    — Architecture Decision Records (ADRs)
game/
  engine/          — Custom voxel engine (client + server)
  textures/        — Block textures (16x16 default pack)
tools/
  research-viewer/ — Local web app for YouTube research (port 8888)
infra/
  k8s/             — RETIRED (see infra/k8s/README.md)
  blossom/         — RETIRED (see infra/blossom/README.md)
  docker/          — Dockerfiles for server images
```

## Key Docs

- `docs/vision/platform-overview.md` — Core vision, world types, cost model, visual strategy
- `docs/architecture/ADR-001-full-custom-engine.md` — Why full custom build
- Research reports that informed the ADRs (engine selection, Bitcoin/Lightning integration, market/policy) live in the internal repo under `docs/research/`.
- `docs/architecture/ADR-002-tech-stack.md` — Rust, wgpu, hybrid Bitcoin, two-tier hosting

## Spec Documents (docs/spec/)

Specs 01-04 carry "AS-BUILT" banners (audit 2026-10-04) where the as-designed text diverges from the shipped engine; read the banner first.

| # | Spec | Lines | Covers |
|---|------|-------|--------|
| 01 | Engine Architecture | 2,583 | **As-designed** 12-crate workspace; **as-built is ONE crate, `game/engine`** (wgpu 29, glam 0.33; no wasmtime plugin host). ECS (hecs), tick loop (20 TPS), threading, asset pipeline. Has an as-built banner |
| 02 | World Format | 3,028 | Block registry (u16), 16x16x16 chunks, palette compression, world gen pipeline, lighting, persistence |
| 03 | Rendering | 2,779 | wgpu pipeline, greedy meshing, texture arrays, 3 GPU tiers, procedural sky, egui UI, resource packs |
| 04 | Networking | 7,451 | UDP + WebRTC dual transport (design; as-built is QUIC + WebSocket, `u32` protocol version), custom protocol, client prediction, 3-tier spectator system, anti-DDoS |
| 05 | Gameplay Systems | 5,050 | Movement, block interaction, inventory, crafting, combat, mobs, game modes, particles/audio; §14 to §16 the Living World (act two) |
| 06 | Economy (file: `06-bitcoin-integration.md`) | 2,473 | Atoms and bits (blocks rival, ideas copy free), Proof of Play (as-built banner), the optional Bitcoin operator layer (LNbits API, revenue splits, creator kit, Signet age verification). The work-meter is RETIRED 2026-11-08 |
| 07 | Platform Services | 1,965 | **RETIRED banner** — operated matchmaking/Agones/session directory cross red lines; remaining: world lifecycle, region simulation, portals, moderation, cost controls |
| 08 | Security & Anti-Cheat | 1,791 | Threat model, server authority, anti-bot, payment security, plugin sandboxing, privacy, incident response |

## Tech Stack

- **Engine Language**: Rust (compiles to WASM for web, native for desktop)
- **Renderer**: wgpu (WebGPU/Vulkan/Metal/DX12 — one API, all platforms)
- **Client Targets**: **PWA-first for alpha** (ADR-003) — WASM + WebGPU in Chromium (Chrome/Edge). Native remains a first-class long-term target but is not gating alpha. Firefox/Safari are out of scope until post-alpha.
- **Alpha Auth**: Sign-in via `mysignet.app` (signet-app) — QR redirect flow only, no deeper Signet protocol integration. See ADR-003.
- **Networking**: Existing crates first (quinn/QUIC), custom protocol when voxel-specific needs demand it
- **Payments**: LNbits (MIT) + Lightning Network + keysend splits
- **Liquidity**: Amboss (~0.5%/tx), mandatory ~1% Lightning fee baked into splits
- **Infrastructure Billing**: BitLaunch (hourly, Bitcoin) — costs paid from transaction flow, not out of pocket
- **Bitcoin Model**: Hybrid — game works without Bitcoin, Bitcoin-enabled servers are flagship
- **Self-Hosting**: Single binary (personal) or the operator's own Docker — same engine
- **Infrastructure / Matchmaking**: ~~Kubernetes, Agones, Open Match~~ RETIRED (red lines 1+2) — discovery is LAN, opt-in self-published Nostr announce, or direct address
- **World Storage**: Pluggable backends, cloud-native snapshots

## Spec Maintenance

**The spec documents are the source of truth. They must always be up to date.**

- When a bug is found and fixed, update the relevant spec with what was wrong and the correct approach
- When a design decision is made or changed, update the spec immediately
- When the tester's feedback changes a gameplay mechanic, update the gameplay spec
- The engine will likely be rebuilt from scratch multiple times — the specs are what survive those rebuilds
- Bug fixes, winding orders, coordinate conventions, physics constants — all of it goes in the spec, not just in git history
- If it's not in the spec, it will be lost on the next rebuild

## Build Priorities

1. Scalability architecture
2. Gameplay systems (movement, block placement, chunk streaming)
3. Multiplayer stability + world persistence
4. Payment integration
5. Visual polish (iterates independently)

## Code Quality: Concrete, Not Cards

**Build for the moon, not for the demo.** Every system should be production-grade architecture that scales to multiplayer, modding, and thousands of concurrent players. The specs describe the destination — the code should be heading there, not just passing today's test.

### The Rule

Every piece of code must be either **concrete** (production-grade, spec-aligned, will survive a rebuild) or **explicitly marked as a bridge** (temporary, with a TODO pointing to what replaces it and when).

### Concrete means:
- **Proper abstractions** — items are items (not "blocks pretending to be items"), tools live in inventory (not a separate field), systems communicate through clean interfaces
- **Spec-aligned** — if the spec says "unified item registry," don't build three separate systems for blocks, tools, and food
- **Multiplayer-ready** — every system should work when there are two players. "Works in single-player" is not enough if it can't be made authoritative
- **Data-driven** — mob definitions, recipes, loot tables in data structures, not hardcoded match statements where possible
- **Decomposed** — no 2000-line god files. Each module has one clear responsibility. If a file is growing past ~500 lines, it's doing too much

### Bridge code (temporary) must:
- Be marked with `// BRIDGE: <what this should become> — replace when <trigger>`
- Be confined to one file/function (not spread across the codebase)
- Be replaced in the next session that touches that system, not left to rot
- Never be built on top of — if the next feature needs the bridge, replace the bridge first

### Before building a new feature, check:
1. Does the foundation support it? (e.g., "Do we have a proper item system before building crafting?")
2. If not, build the foundation first — even if it takes longer
3. If a bridge exists underneath, replace it before stacking

### Known technical debt (fix before building on top):
- **Single-player bypasses GameServer (by default).** NewWorld and LoadWorld run no server, so client-side `GameState::tick()` runs the whole simulation. Opt-in `--solo-hosted` (D3, built 2026-10-26, default NOT flipped) routes single-player through a local, transport-less `HostedServer` (`RemoteTransport::None`, `HostWorld::Lent`, `HostedServer::start_solo`) on the lending host's one tick sequence; it is refused with `--no-lend`, changes no owner row, wire or save version, and starts at one completed-local-world-entry step (`GameState::enter_local_world`; routing and session kinds in `local_routing.rs`). A LAN / online **host** no longer does: since D1 (2026-10-06) it lends its one `World` + ECS to its embedded `GameServer` every tick (`sim_lend.rs`, RAII `LentSim`; one owner per shared system via `SimSystem::lent_owner`, tripwire `World::sim_tally`), so the host's dual sim is gone and joiners are diffed from the host's real world (each joiner's block changes first filtered by its chunk-push sent-set: it hears only of chunks it has been pushed (B2a) or told are local (B2b)). Since D4 slice 2 (2026-10-27, no wire change) a lent world's clock and weather are the server's: one shared phase (`sim_clock.rs`: counter, day clock, night calendar, weather window + trial lock, lightning roll) runs once per logical tick inside the authority (`GameServer::run_clock_phase`, asked for by the host client where it used to step its own counter, phase-token guarded, read back by the client); `/time` and the local bed write the server's clock (`GameState::write_clock`); the server lands strikes round its lowest-index body (the host's slot 0) and the host only presents them. Standalone calls the same functions at its old places; a dedicated server runs the phase inline and now throws lightning round its lowest-index body (none on an empty server; joiners see the fire with no bolt, no strike on the wire). A joined client still rolls presentation-only bolts from its synced window (no strike on the wire). Since D4 slice 3 (2026-10-27, no wire change) a lent world's mob simulation is the server's too: one shared module (`sim_mobs.rs`: products → population → brigand pre-pass → golems → `mob_ai` → breeding → wolf follow → species AI → Leads → seat steering → entity physics → Satoshi) runs once inside the window; the host client hands its seats' input over before it (`GameServer::lent_local_seats`) and lands what the mobs did to its own players from a typed outbox drained right after it (`GameServer::sim_events`: species hits, hostile-melee contacts, births, parrot alarms, steered seats); standalone calls the same phases at its old places. Since D4 slice 4 a shared `sim_death` pass owns rescue/death/drop/attribution and hideout/raid decrements: the authority borrows the host World/ECS at the existing early pre-projectile boundary (`run_host_death_phase`); standalone calls the same pure rules, while dedicated/owned keeps its late post-projectile sweep. Exact entity IDs retain tame/cargo state. Local effects drain immediately via `SimEvents::Deaths`; remote credit keeps its personal/kill-event path with generation checked at queue and send. 32 victims/phase and allocated-byte/count reservations defer inert corpses without losing effects; save/capture waits for unresolved deaths. Remaining: flip the single-player default to `--solo-hosted` after a tester session (owner call); D4 slice 5 moves common machines behind the same bounded local outbox (`sim_machines`, `machine_client`, `server_machines`): the authority borrows the actual world at the established early machine/hopper/projectile boundaries, with independent phase tokens; the later window never repeats them. Standalone uses the same rules at its existing boundaries. `--no-lend` (one release) restores an owning host server. A **joiner** runs no mob world of its own since D2a (2026-10-07, protocol v68): it draws the server's mobs and carts from a render-only mirror (`remote_mobs`), its spawners and raids are off, and the server lands mob melee and lava/fire contact on its body (its health is the server's). Spec 01 §4.1.3, Spec 04 "Hosted mode — the host lends its world", Spec 04 §4.2c.
- **`--no-lend` escape hatch** (BRIDGE, D1 2026-10-06, one release). A host started with `--no-lend` keeps an OWNING server with a second copy of the world, and everything only that path needs: the `HostWorld::Owned` branch of `GameState::tick_hosted_server`, the host→server block-entity mirror (`HostedServer::mirror_host_world_state`), the server's 3×3 refill round joiners (`column_refill_per_tick`), `join_spawn`'s column generation, and the host loopback's generate-apply-evict for a server change in a column the host client has not loaded, and, since C3b-1, a `--no-lend` host's `mirror_host_world_state` overwrites a joiner's changes to shared containers, and, since C3b-2, the five block-use blocks (composter, drying rack, campfire, item frame, hive) split between the host's and the server's copies (neither sees the other's frames, fuel or food; a joiner's food never cooks there), and, since C3c-2, a joiner's shots and carts live only in the server's copy (the host never sees them, and a joiner's cart can stand on a rail where the host's cart stands in the other copy), and, since 0.2.42 (pt1124 review 3 and 4, not fixed), an unsupported torch or lantern can drop twice there (one collectible item per world copy, when both copies process the support break before the AIR broadcast returns), and a joiner's furnace transfers can be overwritten by the host mirror (a take comes back to the furnace, a deposit vanishes after it was paid; pre-existing, now reachable from the redesigned furnace screen), and (review 3 item 4, not fixed) a host's `/we set`/`/we paste` bedrock is placed in the host's copy only (the server copy gets block and meta, no placed bit), so a Creative joiner's break of it is refused as natural bedrock. Since Tier 3 S3, a `--no-lend` process places nothing free and announces no free class. A free bit saved by an earlier session can still reach it. Since Tier 3 S6a, both worlds of a two-world host keep their Plan keep asleep (no copy is taken, nothing is bound or retired), and a build the host's own world finishes never reaches the owning server's copy, so the next receive sets the host's plaque cell back to air (its binding and lineage row go with it; the GPU twin `game_harness_a_two_world_hosts_keep_sleeps` stays ignored for this). Since S11b G3a (2026-12-03) a host's two-cell bed is one edit on its owning server (the foot derives the head, a break clears the pair, a lone head is refused), but the server copy's bed has no placed bit and no author (the host's author is stamped on neither half there, as for every host edit in that copy). Since Tier 3 S8g-2 (grappling hook for joined seats), a joiner's rope is judged on the owning server's copy (its off-hand there must hold the hook), the host's own seats' ropes are sampled into the peer list as on a lending host (`sync_local_ropes`), and the host draws its joiners' ropes from its loopback through the one intake (`rope_wire::intake`); Strict is refused there before any body exists, so only Mirror joiners grapple on a `--no-lend` host. Since Tier 3 S9-4, a `--no-lend` process raises no Great Work and carries field 69 byte for byte, so a credited Laid cell someone replaces there by the same block type keeps its credit at the next awake open (a different block loses it then). Since S9-5 it refuses a Keystone into a sleeping Work's socket (the asleep line), and a Keystone written over there in the step loses its setter only at the next awake open (the restore drops a setter whose cell holds no Keystone, and since the S9-5 fix round gives back a villager hand it spent, so a Survival break there, unrefused on a carried Work, never strands a solo Work); two gaps are accepted there (S9-5 recheck): a `/we` replacement Keystone written over a sleeping Work's Set socket keeps the old setter, and a day mark taken while Works sleep is judged by the place's Life at the next awake beat; and a third (S9-6 carry-in): a garden planting swapped there for another crop family keeps the first planter's record, so its ripening credits that planter. A raised Work's gift gives nothing there (its rows are carried, never installed, so no halo is built; S9-10b). Trigger: delete all of it together one release after D1 ships (after the owner's hosted-ON playtest). Spec 01 §4.1.3.
- **`ServerPlayer` vs `PlayerSlot` duplication** (BRIDGE in server.rs). Save path uses raw ServerPlayer fields rather than PlayerSlot; the two structs will drift. Joiner saves are now server-authoritative per npub on the operator's machine (Sidecar, protocol v87). Joiner saves carry the window's correction debt (v2, protocol v88); v1 records load as obligation-incomplete. Trigger: when save becomes server-authoritative. D2a consequences, same trigger: a joiner's armour points (`InputPacket.armour_points`) are client-asserted and its own health changes (`InputPacket.health_delta`) are reported losses only (eating, regen, starvation and the sleep heal are server-run since C2a), and armour durability does not wear from the hits the server lands on a joiner. Since C1 (protocol v72), `ServerPlayer.inventory` is a maintained shadow for server-simulated players (`joiner_inventory`; gains: pickups, break drops, grants; consumes: plain block placements and accepted interactions via `joiner_actions::take_owed`), log-only until enforcement (C3). Since C2b the shadow also mirrors crafting (inputs and output) and Q-drops, and a grant that doesn't fit spills as a real item.
- **Joiners can ride and use shared steed packs; villager quests remain** (D2a 2026-10-07; D2b closed attack, kill credit, feed, tame, shear, milk, Leads and pet commands). Riding horses, donkeys, mules, Nostriches and server carts works through server-accepted mounts and tick-based steering (D2c-1; Spec 04 §4.2h). Shared steed packs have an implemented D2c-2 path (wire91; combined automated gates and independent source review passed; owner session pending; Spec04 §4.2h.1): sequential unpredicted backed operations in both modes, marker-safe Steed3 saves and current live cargo. Focused real joined/local, physical race/death, keeper reconnect/restart and canonical private-body controls and the complete combined native/GPU/WASM/durability gates passed; they do not replace the owner session. Villager quests remain deferred (trigger: D2c-3). A joiner's bow and slingshot shots are the server's since C3c-2 (fired from the server's body, owned by the joiner, so they reach the server's mobs; Spec 04 §4.2f "Use requests"). Since D4 slice 3 every server (dedicated, `--no-lend`, lending) runs species AI, breeding, Leads and the animals' products in `GameServer::tick` (`sim_mobs`), so `animal_life_simulated` is always set and a joiner's feed, tame, Lead and pet command are served on a dedicated server too (tamed pets keep their npub owner across a restart); a dedicated server still spawns no village population (villager quests deferred). Spec 04 §4.2d.
- **Strict seats use the main hand only** (BRIDGE, `hosted_server/actions.rs` and the client's hand choice). The off-hand (F swap, HUD box, inventory slot) works on every seat as window clicks, but a Strict seat's typed actions carry no hand, so its client keeps the main hand for uses and the server closes the typed action session if a Strict seat claims an off-hand use. The grappling hook is not affected (Tier 3 S8g-2): its off-hand use rides the movement input (`InputPacket.grapple_fire` / `grapple_release`), as the shield does, so a Strict seat grapples like a Mirror seat; Strict is internal and not available on `--no-lend` hosts. Trigger: Strict seats get an off-hand use path. Spec 05 §3.4.
- **`PlayerSlot.charter_comms` reads a local tightening-only policy file** (BRIDGE). Charter has no comms capability — verified 2026-09-05: `comms` is a reserved word in Charter's prose contract, not a shipped clause kind; the published SDK type is a single `kind: 'schedule'` literal. Since 2026-09-28 the file can only LOWER a player's ceiling below the safe default (`Approved`), never raise it — the old self-named `guardian_npub` signature proved nothing, so it is ignored. Raising waits for a real capability boundary. **Since Tier 3 S10a (G3b-1) the file sits behind `capability::can`:** this machine's own seat is resolved by `chat_rules::own_seat_level` (the household's typed-chat limit is `Blocked`; otherwise `Approved`; a `ChatAnyone` grant would be `Anyone`, but no admin line or request for it exists yet), and `charter::file_entry` is folded in after it. The tighter of the two wins, so the file can never raise. A remote seat is still resolved by `charter::comms_level`, capped at `Approved`. Trigger: the Charter comms clause shipping upstream, or a Signet guardian attestation. See `docs/foundations/2026-09-05-world-chat.md §3.3`.

- **`GameServer::tick` is not the whole simulation.** Since D4 slice5 the shared `sim_machines` phase runs hives, growth/saplings, dispensers/droppers, pistons, campfires/smoke, furnaces, composters, keg fuses/blasts, drying racks, villager workstation/gossip maintenance and manual animated construction/plaque completion. Dedicated runs it inside its tick; lending authority borrows the actual host world at the established early boundary and skips it in the later full tick. Hoppers and projectiles have independent owner rows/phases; projectile death timing is preserved. Local furnace Charter/Vow/PoP and local blast effects drain once through a bounded outbox; dedicated/joined completion introduces no monetary settlement. Remaining client-only: chest auto-collection and NPC Builder commission lifecycle/refund policy (commissioned anchors are explicitly excluded from the generic sweep). Dedicated village population and joined villager quests remain deferred; no blanket machine/village/economy parity claim. Trigger: migrate each remaining capability with its actual context, conservation and persistence evidence.
- **Possession check is log-only; a joiner's claimed held item is believed** (BRIDGE, `hosted_server.rs`: the `joiner_inventory::check_placement` call, `handle_entity_attack`, and `run_joiner_interaction`). Since S6b-1 a joined `ItemAction::PlanCopy` pays its Blueprint Paper the same way (`window_ops::believe_pay`, believed within the bound). Since C1 (protocol v72) the server checks each plain block placement against its shadow of the joiner's inventory (`joiner_inventory::check_placement`), but only counts and logs a mismatch (`PossessionTally`, one summary line when the player leaves) and never refuses it, so placing an item the joiner does not hold still succeeds. The item an `EntityAttack` or `EntityInteract` claims is still believed: a modified client can claim a better sword (damage), or food, a bucket or a Lead it doesn't hold; likewise the mining tool it claims (`MinedBlock.tool`), which the server trusts for the drop tier (an accepted interaction's cost is taken from the shadow by `take_owed`, and a shortfall is only logged). A joiner's Q-drop (death lane) charges the greater of the effective-window and raw inventory-take shortfalls to the believed-units bound once (64 + 4/s); past the bound it spawns nothing (`drop_believed` / `drop_refused`). C3d still removes this bounded belief. A joiner's `UseBlock` (C3b-2) pays with the item it claims: what the server's copy can't cover is believed within the believed-deposit bound (64 + 4/s, C3b-2-fix `window_ops::believe_pay`) and refused past it, so a modified client can still frame, compost or cook (then break out) up to that many items it doesn't hold; its shots, casts, reels and campfire lightings (C3c-2) are believed the same way, bounded since C3c-2-fix: ammo the copy lacks costs its own small bucket (16, then one per 4 s; `ammo_believed`), and a bow, rod or Firestarter it lacks costs 1 of the believed bound (`tool_believed`). Trigger: enforcement (C3), once the shadow also sees crafting, chests, slot moves and what the joiner arrived with (with the `ServerPlayer`/`PlayerSlot` debt).
- **Pack/quest carrier custody is not proven** (narrow fix 2026-12, OWNER NOTES 19-22: a Mirror refusal installs nothing, the installed-canonical fence on `GrantUnfit`, Close skips the digest, lock/refill ops served during the death sync, refill held while a carrier flies, a checkpoint refuses an open joined exchange; Spec 04 §4.2h.1, Spec 01 §4.1.5). Open: a Plan swapped for another on an Accepted result (the digest is marker-blind; needs a protocol bump); Mirror grant overflow duplicated at ledger eviction or terminal settle when the client fitted it (R1-2, with or without a carrier; owner call O1 accepted it); save cuts (sidecar vs world, pending departure, autosave fallback, floor spills, outbox eviction of a committed result); Keep restore unparked and unwired; station and join-time preferences in Mirror. Designs: `axenstax-internal/work/tier3/carrier-plan-draft2.md` (shelved), the two carrier-plan reviews in `axenstax-internal/work/tier3/reviews/`. Trigger: the save-cut lane, then C3d.
- **`World::set_block` auto-creates chunks** (`world.rs`, via `chunk_for_block_write`, which inserts a `conjured_chunk` for an absent cell): a write to an unloaded cell conjures an empty chunk instead of failing. Callers cannot tell a missing chunk from a real write; audit callers before relying on it.
- **Five economy owner enums carry `LocalPlayer(pidx)`** and must converge on `Npub` together: `VendorOwner` (`vendor.rs`), `TipJarOwner` (`tip_jar.rs`), `AuctionOwner` (`auction.rs`), `PlotOwner` (`plot.rs`) and `HubOwner` (`market_hub.rs`). (The audit counted four; the code has these five. `ScreenContent::LocalPlayer` in `screen.rs` is a different, legitimate use.)

### Resolved technical debt:
- ~~A host or dedicated server can write a `world.dat` its own opener refuses~~ (save guard, 2026-12-10, no format or protocol change). Every native `world.dat` writer encodes first and checks the exact bytes against the openers' one bound, `handover::checkpoint::WORLD_DATA_BYTES` (64 MiB, through `save_format::check_world_dat_size`), before it deletes or writes a chunk, stages, settles or publishes a sidecar, publishes a staged first save or replaces a file: `save_world_at` (live saves), a host's save and autosave (`save_with_joiners` runs its preflight, `save::check_world_save_size`, before it settles a pending stage), `write_world_folder` (imports), `autosave_world_with`, `write_first_save`, `GameServer::try_save_returning` (dedicated, first save included), `personal_adapter::write_world_snapshot`, and a fork (both saves checked before anything is made; the folder reserved by a failing create, `reserve_world_folder`, so cleanup removes only its own). A world entry clears an autosave older than `world.dat` only after its selected-player writes land (`AutosavePolicy::PreferKeepStale`, `world_open::clear_stale_autosave`). A refused save writes nothing; native shows "This world is too big to save: ... Your last save is safe." and stays in the world (the background autosave toasts once every 10 minutes); the dedicated server keeps running, retries at every autosave and logs the refusal once every 10 minutes. Tests: `test_integration/save_guard.rs` (lowered bound per thread, byte-identical trees, a writer-order lint) and `joiner_stage_tests` (the real hosted save over a pending stage). A selected-player open writes its guarded snapshot before it replaces the frozen joiner seed sidecar (`personal_adapter::select_on_open` → `establish_selected_snapshot`; tests `test_integration/save_guard_sidecar.rs`), and the web save is guarded too (`pack_world_and_size`). Near the bound (90%) and on a refusal the notice names the two largest parts of the save (`save_headroom::note_encoded`); a failed save says its cause (disk full, permission, a visitor's record, the journal, other) from the OS error code (`save_failure::Cause`). Still open: a world past the bound cannot be saved until something in it is removed (nothing shrinks it for the player). Spec 02 §8.4 "The save guard".
- ~~Joiners run a private mob world and take hostile damage from it client-side~~ (D2a, 2026-10-07, protocol v68). The server's mobs and carts reach joiners through a per-client, changed-only entity diff (`entity_broadcast`: 80/96-block interest radius, velocity + render flags on `EntityUpdate`; a late joiner's empty interest set replaced the backfill) and are drawn from a render-only mirror in its own ECS (`remote_mobs`). The server lands hostile melee, lava/fire contact and explosion blasts on every joiner's body (a joined client no longer applies blast damage to itself) (`GameServer::tick_player_hazards`, the client's rules shared as `combat::hostile_melee_tick` / `survival::contact_hazard`); a joiner's health is the server's, with its client-owned changes reported as `health_delta` and reconciled (`health_sync`). The server's non-lethal starvation-floor BRIDGE is gone: since C2a (v73) the server runs every joiner's metabolism (local slots keep `tick_timers()` only), a joiner eats and sleeps by `ItemAction` request (the sleep sets its server spawn and heals it, once a night, no night skip), and a reported heal counts as nothing (`MAX_REPORTED_HEAL_PER_INPUT` is gone). Spec 04 §4.2c, §5.3.2; Spec 05 §6.4.1.
- ~~`HostedServer::mirror_host_world_state` is O(block entities) per call~~ (D1, 2026-10-06) — gone from the default path: a host lends its server its one world, so there is no second copy to mirror. It survives only on a `--no-lend` host (BRIDGE, deleted with that flag), where the server keeps its own copy and would otherwise spill stale chest contents.
- ~~`HostedServer` local-player position-trust path (BRIDGE)~~ — **design, not debt** (MP step 1 + D1, 2026-10-06, Q1 trap 9): a host's local slots stay position/health-trusted because the host is the authority's own machine, and on a lent world the client that moves them also owns the world — simulating its own players' input there buys no authority. `ServerPlayer`/`PlayerSlot` stay dual for local slots; on a lent world a local slot's edits are broadcast without the joiner budget/validation. Every joiner has ONE position, the server-simulated one: the joiner predicts it and reconciles against `last_acked_input` (snap beyond 1 block, camera glide below). See `docs/spec/04-networking.md §5.3.1`.
- ~~Dispenser arrows on a dedicated server are invisible to joiners~~ (MP-A3, 2026-10-06, protocol v67). `GameServer::tick` now runs the same `entity::tick_projectiles` the client runs wherever `simulates_block_machines` is set, and the entity diff (`entity_broadcast` since D2a) broadcasts projectiles as `EntityKind::Projectile`; joiners render them from `remote_entities::RemoteProjectiles`. Same change: a dead joiner stays dead on the server until it sends `PacketType::Respawn` (the 40-tick server-copy revive BRIDGE and `PlayerCombat.respawn_timer` are gone). Spec 04 §4.2b.
- ~~`JoinRequestPacket.player_name` is client-asserted~~ (Phase 4 cutover, 2026-06-16, protocol v49). The multiplayer-identity design (`docs/spec/04-networking.md §1.8`) replaces this with `auth_event: SignetAuthEvent` + `handle_credential: Option<SignetCredential>` — handle sourced from the signed kind-31000 `display-name` tag, never from the client string. Batch A bounded + sanitised the field as short-term hardening. **Phase 4 cutover IMPLEMENTED 2026-06-16** (protocol v49): the handshake reorders (authed client waits for `ChallengePacket` → signs `{nonce, origin}` off the main loop → sends `JoinRequest` with the signed `auth_event`); the server verifies any present auth_event (tamper/invalid → reject) and rejects an *absent* one on a sign-in-required host (`HostedServer.require_signin`, `true` for the QUIC LAN host; **the dedicated server requires sign-in by default too since 2026-10-06** (owner decision O-7 #3) — `--allow-guests` / `AXENSTAX_ALLOW_GUESTS=1` opens it to guests, the old `--require-signin` / `AXENSTAX_REQUIRE_SIGNIN` are accepted no-ops, and the `<identity-dir>/require_signin` file (console toggle / admin command, exactly `true` or `false`) overrides both, `server_policy`). Native `ws://` joins to a dedicated server sign in when a signer is restored (`connect_websocket_authed`); the web build has no sign-in and no join at all since Tier 3 S10a (an anonymous offline sandbox; its Join Game shows a desktop-app message). `USE_SIGNET_AUTH` is **retired** — identity is policy-driven (`hosted_server::resolve_join_identity`), not flag-gated. `player_name` is now a **display fallback only**, never trusted; the verified npub is stored on `ServerPlayer.verified_pubkey` for economy-block ownership; collisions get a `-<npub-suffix>` readable label, and a client-side **inspect view** (`hud_ui::draw_player_inspect`, fed by `RemoteClient::roster` + the npub now on the `Joined` event) shows each present player's full, copyable npub. The signing bridge exists on **native only**: `game_loop::native_join_sign_driver` (restored bunker on a worker thread). The web half was never finished — `wasm_auth::js_sign_driver` consumes `window.__axenstax_sign_auth_event`, but nothing defines it (audit 2026-10-04), and the web build is now an anonymous offline taster anyway, so there is no web sign-in path. **Remaining = owner live test only** (2-machine LAN with a real bunker pair, native↔native + native↔dedicated). See `docs/foundations/2026-04-20-engine-signet-auth.md` + `docs/goals/2026-06-16-phase4-signet-multiplayer-auth.md`. **Charter Phase 1 decoupled 2026-05-09** when Charter pivoted to rev. 7 mechanism A (relay-read only, no bunker calls in the hot path) — Spec 10 delivered on main. **The in-engine schedule-Charter gate was STRIPPED 2026-05-26** (the `charter::check` session-start gate, the deny overlay, `charter-*.js`, and the `/auth` Charter store are gone — superseded by the standalone `@forgesworn/charter` SDK shipped upstream 2026-05-25; preserved in git history). Note: the unrelated `charter_allows_sats` Bitcoin parental-gate on `PlayerSlot` is untouched and remains live. The signing-bridge gap still applies to Phase 4 only, plus future Charter mechanism B/C/D specs when they ship. See `docs/spec/08-security-anti-cheat.md §9.0.1` for threat model.
- ~~`main.rs` is too large~~ — decomposed into game_loop.rs, block_interact.rs, chunk_stream.rs, spawning.rs. **Caveat (audit 2026-10-04): the weight just moved — `game_loop.rs` is now about 24,700 lines**, far past the ~500-line guideline; splitting it is open debt
- ~~`held_tool` is a separate GameState field~~ — now in PlayerSlot.hotbar_slot
- ~~Tool cycling via T key~~ — replaced by proper inventory/crafting system
- ~~`static Mutex` for world name~~ — now a field in GameState and GameServer
- ~~No unified Item type~~ — Item enum covers Block, Tool, Material
- ~~Tool persistence broken~~ — all item types (blocks, tools, materials) now serialized with full data. Legacy saves auto-upgrade on load
- ~~Entity models rebuilt every frame~~ — model parts cached per MobType via LazyLock
- ~~`GameServer.tick()` doesn't exist~~ — server now runs world time, water/leaf decay, mob AI, entity physics, combat. HostedServer calls it
- ~~World time 4× speed for alpha~~ — rolled back post-playtest. `GameState.world_time_step` defaults to 1 in `main.rs::GameState::new`; server.rs world-time increment matched. `/time speed <n>` remains for runtime override testing. See `docs/foundations/2026-05-07-engine-commands.md`.
- ~~Mob AI targets player 0 only~~ — targets nearest player from all positions
- ~~Footstep sounds player 0 only~~ — triggers for all local players
- ~~`HostedServer` hardcoded is_creative/difficulty~~ — reads from world metadata
- ~~Mob spawning lived only in client-side `impl GameState`~~ (Task 1b) — now a pure free function `spawning::tick_mob_spawning` called from both GameServer and the single-player client path. GameServer runs the 400-tick cycle for hosted games.
- ~~Falling blocks coupled to renderer via `renderer.upload_chunk_mesh` inside `tick_falling_blocks`~~ (Task 1c) — extracted to pure free function `falling_blocks::tick_falling_blocks` returning `Vec<BlockChange>`. Mesh rebuild is now a separate client-side pass on dirty chunks.
- ~~`HostedServer` input processing trusted client-provided position for ALL players~~ (Task 1d, partial) — remote players are now server-simulated via `PlayerIntent::from_input_packet` + `Player::tick`, with horizontal speed cap as anti-cheat seed. Local players stay position-trusted by design (see the entry above).
- ~~`HostedServer` ran on a dedicated thread + tokio runtime, incompatible with `wasm32-unknown-unknown`~~ (Phase 2) — HostedServer is now main-loop-driven: `tick()` is called from the client's existing 20 TPS accumulator; channel transports replace mpsc between threads. The QUIC accept thread + LAN broadcaster stay native-only and are feature-gated; on WASM `max_remote_players` clamps to 0. The `transport`/`server`/`hosted_server` modules compile cross-platform.
- ~~`StateUpdatePacket.entity_spawns`/`updates`/`despawns` declared but never populated~~ (Phase 3a) — HostedServer now assigns a stable `ProtocolId` component to each mob on first broadcast and emits spawn/update/despawn deltas each tick via `diff_entities`. Unit tests cover first-broadcast spawn+update, subsequent-update-only, exactly-once despawn, and id stability.
- ~~Multi-player save silently dropped Player 2 on load~~ (Phase 0) — `chunk_stream::initial_load` pre-allocates PlayerSlots + GPU resources + screen layout to match the saved player count before running the restore loop. Split-screen stays native-only, so WASM continues to restore only slot 0. Covered by three new integration tests in `test_integration/save_load.rs`.
- ~~No engine command surface (chat / `/time` / `/gamemode` / etc.)~~ (2026-05-08) — engine commands feature delivered. Module: `game/engine/src/commands/` (parser, registry, dispatcher, 7 built-ins) + `chat_ui.rs` (egui overlay). T or / opens chat in-game, gameplay input gates while open, World Integrity Ledger flags persist on cheats. Plugin-shaped for cross-game lift. Spec: `docs/foundations/2026-05-07-engine-commands.md`. Phase 5 (multiplayer command sync) and Phase 6 (tester UX playtest) deferred per the spec. Non-`/` lines are now world chat on the transport (`ChatSay`/`ChatDeliver`, protocol v60), not a local echo — native only. See `docs/foundations/2026-09-05-world-chat.md`.
- ~~Survival mode starts with a full inventory~~ (2026-05-07) — `Inventory::new()` returns empty; creative still gets its starter blocks via `chunk_stream::initial_load`. Spec 05 §4 updated.
- ~~In-game "Switch user" button labelling + world list always single-column~~ (2026-05-07 + 2026-05-21) — renamed to "Log out". Initially switched to `horizontal_wrapped` for 2-column desktop layout, but 2026-05-21 playtest showed kids didn't notice the vertical-scroll affordance and treated the 2×2 grid as "only 4 worlds available". Reverted to single-column vertical scroll with `auto_shrink([false, false])` so many-worlds saves are clearly scrollable.

## Daily Build-Test Workflow

Every build session follows: **Build → Test Sheet → Playtest → Feedback → Next Build**.

- Workflow doc: `docs/workflow/daily-build-test.md`
- Test sheets: `docs/test-sheets/YYYY-MM-DD-build-name.md`
- The build session builds unattended, generates test sheet with checklist + questions
- The tester runs through the test sheet, answers questions, adds notes
- The tester's feedback drives the next build session
