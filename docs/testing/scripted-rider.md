# The scripted rider: the Gate across three machines, with nobody playing

`axenstax-rider` runs the ride between worlds (Tier 3 S12, spec B) on three real machines over a real
network, with no keyboard or mouse. It is the engine's own client and host, headless: the same
`GameState`, the same online host and contact join, the same Gate checks, the same packets. It prints what
happened as JSON lines, so whoever runs it on each machine can read the log and pass it on.

It is **test tooling, never part of the player build**. It is compiled only with the cargo feature
`scripted-rider`, which is off by default; `cargo build --release`, the packagers and trunk never build it,
and `check.sh` fails if the engine binary ever contains its marker (`axenstax-scripted-rider`).

## What it does and does not do

- It uses this machine's own signed-in persona and its restored NIP-46 session. It never signs in, never
  adds a contact, never admits anyone, and has no flag that skips a check. Contacts, admission, the
  household's rules, the lamp and the departure check all apply as they do for a player.
- It adds no service of its own. A host role listens for joiners on its own machine exactly as the game's
  Host online does; relays carry only the setup of each join, as they do in the game.
- It opens, makes and hosts worlds through the lobby's own actions, sets a line through the arch window's
  setter (as the host's own seat: a line may name a current Kin or Kith contact, or the holder of one of the
  world's open letters, as in the game), and boards a cart with the real right-click.
- Only with `--fixture`, and only in this machine's **own** world (a local world, or the host's world before
  it is hosted), three things stand in for building and walking: an arch is laid out when the world has none,
  a parked cart is put at the start of the run-up if none stands there, and the rider's body is set down
  beside it. Use `--fixture` on worlds made for the test. Without it the tool changes nothing in a world: it
  needs a real arch, a parked cart and the rider beside it. At a far host nothing is ever stood in: the
  arrival cart rolls out to the run-up's start and stops there with the rider still in it; the tool gets off
  with the player's Jump key (at home and joined alike), and the far server seats the rider when it clicks,
  checking reach and the cart as for any joiner.

## What it needs

- Linux, with a GPU whose Vulkan driver can hold the block atlas (more than 506 texture array layers; any
  real GPU, not llvmpipe). Nothing is drawn on screen, so no display is needed.
- The same build prerequisites as the game (`libudev-dev`, a Rust toolchain).
- The game itself closed on that machine while the tool runs (they share the data folder, the online port
  and the sign-in). To run two roles on one machine, give each its own `AXENSTAX_DATA_DIR` (each then needs
  its own sign-in).

## Build

```bash
cd game/engine
cargo build --release --features scripted-rider --bin axenstax-rider
# the binary: <target dir>/release/axenstax-rider
```

Check that the player build has none of it (the same check `check.sh` runs on its build):

```bash
cargo build --release
! grep -aq axenstax-scripted-rider <target dir>/release/axenstax-engine && echo "clean"
```

## What the owner does once

1. **Sign in on each machine** in the game itself (Sign in, scan the QR code with the phone). The session is
   kept; the tool restores it at every start. Then **play online once** on each (Host online, or Join a
   friend): the first time asks the phone to approve this install's online key.
2. **Make the three personas contacts of each other** at Kin (or Kith), on all three machines (A has B and C,
   B has A and C, C has A and B), so the contacts sync brings them to each machine.
3. **Visit B and C once by invite from A.** A line opens only to a host whose online key A has learned
   ("Visit them once by invite first, then the line opens."). The tool can do this visit (below), or the
   owner can do it in the game.
4. Keep the phone's signer able to answer: every join is signed by it.

## Running each part

Every run writes events to stdout, one JSON object per line, and nothing else (logs go to stderr; set
`RUST_LOG=info` for more). Commands go in on stdin, or, better for a background run, appended to a file
named by `--commands`. Run it in the background with stdout to a file, and read that file:

```bash
R=<target dir>/release/axenstax-rider
touch /tmp/rider.cmd
$R host --world gate-b --create --fixture --line <npub of A> --commands /tmp/rider.cmd > /tmp/rider.jsonl 2> /tmp/rider.log &
tail -f /tmp/rider.jsonl
echo "set_line <npub of C>" >> /tmp/rider.cmd     # a command
```

### Roles

```
axenstax-rider host  --world NAME [--create] [--fixture] [--arch X,Y,Z] [--line NPUB] [--print-invite] [--commands FILE]
axenstax-rider ride  --world NAME [--create] [--fixture] [--arch X,Y,Z] [--line NPUB] [--commands FILE]
axenstax-rider visit --invite LINK
common: [--signin-timeout SECS]   (how long to wait for the signed-in persona; default 180)
```

- `host` (machines B and C): opens the world, finds its arch (`--arch`, else the world's working arch,
  else, with `--fixture`, lays one out 30 blocks above the spawn), sets the line to `--line` if given, saves,
  and hosts the world online by contact through the lobby's Host online. `--print-invite` also prints the
  invite link. It is a bearer link: pass it only to the machine that visits, and cut the `invite` line out of
  any log you share.
- `ride` (machine A): opens the rider's own world, finds or lays out its arch, sets the line if given, and
  waits for `ride`.
- `visit`: joins by an invite link, waits 5 seconds in the world, leaves, and exits. This teaches A the
  host's online key (step 3 above).

`--world` is a world's folder name (1 to 32 letters, digits, `-` or `_`), never a path. `--create` makes
the world when there is none, as the lobby's Create does with its defaults. The world keeps its arch and
line, so later runs need no `--line`; a rider still needs `--fixture` for the cart and its place.

### Commands

| Command | Who | What |
|---------|-----|------|
| `ride` | rider | Board the cart at the start of the arch's run-up (at home, or the arch landed under when joined) and ride it through. |
| `set_line NPUB` | host, rider at home | Set the arch's line (the arch window's setter, as the host's seat). |
| `clear_line` | host, rider at home | Clear it. |
| `go_back` | rider | In the lobby after a crossing that closed: the Travelling screen's Go back button. |
| `status` | both | Print a `status` event. |
| `quit` | both | Save, leave, exit 0. |

A command may also be JSON: `{"cmd":"set_line","to":"npub1..."}`.

## The event log

Every line is `{"event": NAME, "t": SECONDS, ...}`. Personas are npubs (null for bytes that are no key), cells `[x, y, z]`. Text the game
showed a player is passed on word for word.

| Event | Fields | When |
|-------|--------|------|
| `started` | `marker`, `role`, `version`, `protocol` | First line. |
| `waiting_for_sign_in` | `status` | No persona yet after 2 s (a machine with an admin confirms on the phone). |
| `signed_in` | `npub` | The persona this machine plays as. |
| `setup` | `what` (`arch_built`, `cart_placed`, `stood_beside_run_up`), `keystone` or `cell` | A stand-in in the own world. |
| `arch` | `keystone`, `layout_valid`, `line_to` | The arch found. |
| `line_set` | `keystone`, `to`, `ordinal` | A line set. |
| `line_cleared` | `keystone` | A line cleared. |
| `lamp` | `keystone`, `lamp`, `text` | The rider's own lamp after a line change. |
| `home_ready` | `world`, `keystone`, `lamp` (`green`, `red`, `dark`, `off`), `text` | Rider ready at home; `text` is the lamp's reason when not green. |
| `hosting_started` | `npub`, `world`, `keystone`, `line_to` | Host online. |
| `invite` | `link` | With `--print-invite`. |
| `joiner_arrived` / `joiner_left` | `npub` | Host: a verified joiner came or went. |
| `boarded` | `keystone`, `cell`, `joined` | Seated in the cart at the run-up's start. |
| `gate_entered` | `own: true`, `keystone`, `lamp` (`green`...), `text`, `dest` | The rider's cart entered its own arch (the ride out). |
| `gate_entered` | `own: false`, `keystone`, `lamp` (`lit`, `lit_for_you`, `dark`), `dest_tag`, `dest` | The far server said the cart entered its arch (packet 84). `lit_for_you` is the way home. |
| `ride_on_asked` | | The game asked "Ride on to <name>?" (a ride on leaves only on the press); the rider answers Ride on. |
| `crossing` | `state: "underway"`, `to`, `said` | The Travelling screen. |
| `joined` | `host`, `world` | Connected to a far host. |
| `gate_state` | `keystone`, `lamp`, `dest` | The far host told this client of an arch (packet 83); `dest` is matched against this machine's contacts. |
| `home_line_offered` | `keystone` | An arch's lamp is `lit_for_you`: its line names the rider. |
| `landed` | `host`, `keystone`, `cell`, `in_arrival_cart` | Seated in the arrival cart on a told arch's run-up. The next `ride` boards at this arch. |
| `arrived_unconfirmed` | `host`, `cell` | 15 s in the far world without being seen in an arrival cart. Not a landing: the ride is reported as an error, and a further `ride` is refused. |
| `left` | `host` | The connection to that host ended. |
| `crossed_home` | `world`, `in_cart` | Back in the own world, locally. |
| `toast`, `notice` | `text` | A toast or lobby notice the game showed. |
| `error` | `what`, `text`, and `why` / `refusal` | `crossing` (the line closed, with the reason), `connection`, `set_line` (`refusal`: `NotAContact`, ...), `ride`, `world`, `host`, `sign_in`, `visit`, `quit` (the world was not saved; send it again), `go_back`, `command`. |
| `status`, `quit`, `visited` | | Replies. |

Exit codes: 0 after `quit` or a visit; 2 for a bad command line, no sign-in, no world or no arch; 3 when
hosting or a visit could not start.

## The A to B to C session, step by step

Write `A`, `B`, `C` for the three personas' npubs (each machine's `signed_in` event prints its own). Start
in this order; wait for each event named before going on.

**Once only**: on B and C start the host with `--print-invite` (step 1 and 2 below), and on A run
`axenstax-rider visit --invite <link from B>`, then again with C's link. Wait for `visited` each time.
After that, A's lamps can turn green.

1. **C**: `axenstax-rider host --world gate-c --create --fixture --line B --commands /tmp/rider.cmd > /tmp/rider.jsonl &`
   Wait for `hosting_started` (its `line_to` is B).
2. **B**: `axenstax-rider host --world gate-b --create --fixture --line A --commands /tmp/rider.cmd > /tmp/rider.jsonl &`
   Wait for `hosting_started` (its `line_to` is A).
3. **A**: `axenstax-rider ride --world gate-a --create --fixture --line B --commands /tmp/rider.cmd > /tmp/rider.jsonl &`
   Wait for `home_ready` with `"lamp":"green"`. If it is red, its `text` says why (for example, the key not
   learned yet: do the visit).
4. **A**: `echo ride >> /tmp/rider.cmd`. Expect `boarded`, `gate_entered` (`own: true`, `dest` B),
   `crossing`, `joined` (host B), `landed` (host B). **B** sees `joiner_arrived` (A).
5. **B**: `echo "set_line C" >> /tmp/rider.cmd`. Expect `line_set`. **A** sees `gate_state` with `lamp`
   `lit` and `dest` C.
6. **A**: `echo ride >> /tmp/rider.cmd`. Expect `boarded` (`joined: true`), `gate_entered` (`lit`, `dest`
   C), `left` (B), `crossing`, `joined` (C), `landed` (C). **B** sees `joiner_left`, **C** `joiner_arrived`.
7. **A**: `echo ride >> /tmp/rider.cmd` (back through C's arch, whose line names B). Expect
   `gate_entered` (`lit`, `dest` B), `joined` (B), `landed` (B).
8. **B**: `echo "set_line A" >> /tmp/rider.cmd`. **A** sees `gate_state` `lit_for_you` and
   `home_line_offered`.
9. **A**: `echo ride >> /tmp/rider.cmd`. Expect `gate_entered` (`lit_for_you`), `left` (B) and
   `crossed_home` (world gate-a).
10. Everyone: `echo quit >> /tmp/rider.cmd`.

If an `error` event appears, pass it on as it is: its `text` is the game's own line. After a crossing that
closed, `go_back` takes A home (from A's own world only; a ride on from a far world has nothing to go back
to, and A is in the lobby: start A's `ride` role again).

## How it is tested

- `cargo test --lib scripted_rider` (no GPU): the command line, the commands, the event lines, the fixture
  arch's layout, and the build boundary (the feature off by default, the binary requiring it, the engine's
  three seams, the `check.sh` marker check).
- `cargo test --lib -- --ignored --test-threads=1 game_harness_the_scripted` (a GPU): the rider's driver on
  the real `GameState` riding A to B to C and home against in-process far hosts, and the host's driver
  hosting through the lobby, setting lines and reporting a Gate joiner. The network edges are stood in for
  as in `gate_crossing.rs`; the three-machine run is what covers them.

## The engine's seams

Three, each compiled only for tests or with the feature (`check.sh` reads Cargo's build record to confirm the
engine binary was built without the feature and without the rider binary, then greps that binary for the
marker): the module declaration (`lib.rs`), the headless
`GameState` constructor (`GameState::new_headless_routed`, `lib.rs`), and the read-only peek at a received
packet 84 (`RemoteClient::gate_entered_for_test`, `remote_client.rs`). No player-facing code changed.
