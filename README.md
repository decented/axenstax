# Axe'n'Stax

An open-source, self-hostable voxel sandbox. Custom engine, custom client,
custom server — nothing forked or ceiling-limited from an existing project.

When you can make anything, the game is making places alive: bloom, feasts and common ground, with credit that travels with every idea.

**Sovereignty first.** You own your world, your identity, and the server it
runs on. Play solo, self-host with friends, or run a public server — the
game is fully playable, and fully fun, with no money involved at all. The
focus is building, exploring and owning what you make. See `docs/vision/`
for the full thinking behind that ordering.

## Download

### Linux (Mint, Ubuntu, Debian): install with automatic updates

This is the easiest way on Linux. Open a terminal and paste these three lines, **once**:

```bash
curl -fsSL https://decented.github.io/axenstax/apt/axenstax.gpg | sudo tee /usr/share/keyrings/axenstax.gpg > /dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/axenstax.gpg] https://decented.github.io/axenstax/apt stable main" | sudo tee /etc/apt/sources.list.d/axenstax.list
sudo apt update && sudo apt install axe-n-stax
```

Then open **AxeNStax** from the menu. New versions arrive through your normal Update Manager, like any other software.

- **Why not just `sudo apt install axe-n-stax`?** Axe'n'Stax isn't in Mint's or Ubuntu's own software lists. The first two lines tell your computer where to find it: the first saves the key that proves the files are ours, the second adds the Axe'n'Stax package list. Then `apt install` works.
- **Where it comes from.** The package list is a set of signed files served by GitHub Pages at `https://decented.github.io/axenstax/apt`. No server of ours is involved.
- **Already installed from a `.deb`?** Run the three lines anyway. Your copy becomes the one that updates, and your worlds are kept.
- **Copy your worlds first** if you're moving up from 0.5.5 or older. They're in `~/.local/share/axenstax`.
- **To stop updates:** `sudo rm /etc/apt/sources.list.d/axenstax.list /usr/share/keyrings/axenstax.gpg`. **To remove the game:** `sudo apt remove axe-n-stax` (your worlds stay).

### Every download

Download the latest release from **[Releases](https://github.com/decented/axenstax/releases/latest)**:

| System | Download | How to install |
|---|---|---|
| Linux (Debian, Ubuntu, Mint; 64-bit) | `axenstax-engine_<version>_amd64.deb` | For updates, use the [three lines above](#linux-mint-ubuntu-debian-install-with-automatic-updates) instead. Otherwise open it in your software installer, or run `sudo apt install ./axenstax-engine_<version>_amd64.deb`, and download the next version yourself. |
| Windows 10 and 11 (64-bit) | `Axe-n-Stax-<version>-Windows-x64-Setup.exe` | Run it. It installs for your account without administrator rights, adds **Axe'n'Stax** to the Start menu and can add a desktop shortcut. To update, run the newer installer; your worlds are kept. Uninstall from Settings → Apps. |
| Android (arm64) | `axenstax-engine_<version>_arm64-v8a.apk` | Back up your worlds first. Install the signed APK over the existing app to keep its local data. |
| Windows, no install | `Axe-n-Stax-<version>-Windows-x64.zip` | Unzip it and run `Axe-n-Stax.exe`. |

Windows may warn about an unrecognised app because the game isn't code-signed: choose **More info** → **Run anyway**. Windows keeps your worlds and settings under `%APPDATA%\axenstax`.

`tools/packaging/build-local.sh deb` builds the `.deb`, `tools/packaging/package-windows.sh` the Windows downloads (cross-built on Linux with MinGW and NSIS), and `tools/packaging/publish-apt.sh <version>` publishes the apt repository.

## Links

| | |
|---|---|
| Home | [axenstax.com](https://axenstax.com) |
| Play in your browser | [play.axenstax.com](https://play.axenstax.com) |
| Download the desktop app | [docs.axenstax.org/download](https://docs.axenstax.org/download) |
| Player guide | [wiki.axenstax.com](https://wiki.axenstax.com) |
| Learn | [learn.axenstax.com](https://learn.axenstax.com) |
| Specs and design docs | [docs.axenstax.org](https://docs.axenstax.org) |
| Project | [axenstax.org](https://axenstax.org) |
| Privacy | [axenstax.com/privacy](https://axenstax.com/privacy) |

The code for every site above lives in `tools/sites/` (see "Building it yourself" below).

## Web taster vs. native

There are two ways to play:

- **Web taster** (`play.axenstax.com`) — an anonymous, local, single-player
  sandbox that runs entirely in your browser (WASM + WebGPU, Chromium-based
  browsers for now). No sign-in, no account, no multiplayer, nothing saved
  or sent anywhere beyond your machine, with one exception: if you type a
  Minecraft username to import a skin, that name goes through our game
  site to Mojang, and is held in memory for a few minutes. It's a taste of the game, not the
  full platform.
- **Native** — the full desktop build. Sign in with a self-sovereign
  [Signet](https://mysignet.app) identity, run or join a self-hosted
  world, and keep your own keys. Nothing about the game requires money,
  and the platform never holds your keys.

Both come from the same engine and the same codebase — the web build is a
restricted subset, not a separate product.

## What changes in 0.7.0

The world has a new look. Torches glow warm, corners sit in soft shade and far
hills fade into haze. Every block, crop, item, animal and machine is redrawn,
track lies on sleepers, and flowers are plain plants. **Settings → Graphics →
Classic look** brings the old pictures back. Worlds and multiplayer work between
0.6.0, 0.6.1, 0.6.2 and 0.7.0. See the
[0.7.0 notes](docs/reviews/2026-12-16-release-0.7.0.md).

## What changed in 0.6.2

The automatic save is written in the background, so the game no longer stops
for it, and neither does a dedicated server. A controller has a menu of its own
(press **View**) for the map, the list of every item, Challenges and commands.
Worlds and multiplayer work between 0.6.0, 0.6.1 and 0.6.2. See the
[0.6.2 notes](docs/reviews/2026-12-15-release-0.6.2.md).

## What changed in 0.6.1

A parrot on your shoulder no longer pushes you along, and you can get it down:
sneak and right-click with an empty hand. The Cornerstone and the guides also
say plainly that, working alone, you set the second Keystone yourself. Worlds
and multiplayer work between 0.6.0 and 0.6.1. Update the host or server too,
because it decides how everyone in its world moves. See the
[0.6.1 notes](docs/reviews/2026-12-14-release-0.6.1.md).

## What changed in 0.6.0

**Update every player and every server together, and copy your worlds first.**
This version uses protocol 121 and save format 91. It can't play with 0.5.5
or anything older, and 0.5.5 can't open a world that 0.6.0 has saved. An
autosave counts as a save. Stop the game or server, copy the whole world
folder and keep the copy until everyone has settled in. In a browser,
download a backup from the old version and close its tabs. See the
[upgrade notes](docs/testing/millrace-upgrade.md).

Plenty belongs to a place, and it gives people their time back. This version
is about what they do with it.

- Start beside a river at [Millrace Crossing](docs/player-guide/millrace-crossing.md),
  with a broken bridge, a mill that isn't running and a track that could go
  two ways. It's a new kind of Survival world to choose, and none of it has
  to be mended.
- A Town can raise an [Aqueduct](docs/player-guide/great-works.md#the-aqueduct).
  Its gift goes to the neighbours: other settlements within reach need less
  Food to thrive.
- A Town can raise a [Library](docs/player-guide/great-works.md#the-library),
  in a world that runs on a dedicated server or a Keep. People choose which
  of their own drawings to leave. Anyone who visits can copy one and build it
  with their own world's blocks, or change it and draw something new. The
  drawing travels. The materials don't.
- Two people on one sofa can raise a full Great Work together, each with
  a pad and a window of their own. A
  [controller](docs/player-guide/controls.md#gamepad-controller) now works the
  Cornerstone, Work Plaque, Library, Hearth and Gate Arch windows.
- The Hearth and the Cornerstone say more about what a place is waiting for
  and what ground a Great Work needs.
- Larger guide text, less motion, captions for nearby sounds and left-handed
  touch controls are in Settings. Trees turn with the seasons, and the sun
  crosses the sky from east to west.

Worlds are looked after better too. A power cut soon after a new world's
first save can no longer lose its blocks. A world that only ever had an
automatic save shows in the list. One world can't be open in two copies of
the game at once. A world published from the operator console goes in while
the server is stopped, so the old one can't be saved over it. Saves are quicker,
although a large one can still cause a short pause.

## What changed in 0.5.5

Phones and 4:3 tablets get more room to play. The movement stick stays clear of
the hand-swap box. All nine hotbar slots have a clear tap target. Double-tap
Jump in Creative to fly. In a Trial, tap **Steps** to see the objective and
**Hide** to put it away. The inventory has searchable **Explore** and **Recipe
Book** panels. Android uses the system keyboard for signs and books.

Native autosaves now keep track of mined-out sections when you recover a
world. Saving the recovered world clears the old blocks from the manual copy.
Earlier autosaves can lack the information needed for this repair.

When a signed-in visitor leaves, the host keeps their bag with the running
world until the next save. A crash can still lose unsaved progress. Reopening
the last complete save brings the chests and visitors' bags back together.
Save before handing a world to another host.

**Both 0.5.4 and 0.5.5 use protocol 120 and save format 89.** Earlier builds
need updating before they can join. Back up worlds before their first save in
format 89. Keep the backup if you might return to an older build.

See the [phone and tablet checks](docs/test-sheets/2026-12-12-mobile.md).

## What changed in 0.5.4

A working mill can keep helping the town when the chest is full. Leave the
wood for the next visitor, give them a Plan and see what they make of it.
If an Auto build needs to change, its starter can stop it at an ordinary
chest with room for the unused paid blocks. Finished work stays in place.

New worlds use terrain v4. Existing worlds keep their original generator.
Plans remember block orientation, and the Railway Station Plan, books
and signs give a place more ways to tell its story.

See the [playtest sheet](docs/test-sheets/2026-12-12-protocol-120.md),
[missions](docs/missions/latest.md) and [roadmap](docs/roadmap.md).

## Building it yourself

### Prerequisites (host)

```bash
sudo apt install libudev-dev   # required by gilrs (gamepad support)
# rfd's xdg-portal backend needs xdg-desktop-portal at runtime — standard on
# any desktop Linux, nothing extra to install.
```

You'll also need a stable Rust toolchain (`cargo`) on the host — builds run
on the host, not in a container or VM.

### Build the engine

```bash
cd game/engine && cargo build --release
```

The binary lands at `build/release/axenstax-engine` (relative to your
`CARGO_TARGET_DIR`, or `game/engine/target/release/` if you didn't set one).

### Run the sites

Six small FastAPI apps make up the web side (game, docs, marketing, wiki,
learn, project). Each has its own `tools/sites/<name>/start.sh` (first run
sets up its own venv), or bring them all up together:

```bash
tools/sites/start-all.sh   # tools/sites/stop-all.sh to stop
```

### Release channel

Native builds check for updates over a Nostr-based release channel (see
`tools/release/`). The signing key for that channel is kept manual and
local to the person cutting a release — **it is never added as a GitHub
Actions secret**, so a compromised workflow or a malicious PR can never
forge a release signature.

### Verify your changes

```bash
./check.sh            # clippy (-D warnings), build, full test suite, WASM
                       # bundle build + size gate, every site's Python tests
./check.sh --smoke     # + a Playwright smoke test against a running site
```

`check.sh` is the single regression gate. Run it locally before you open a PR;
the same script can be run on a hosted runner on demand (Actions -> Check -> Run
workflow), but it is not yet triggered automatically on pushes or PRs, so green
on your machine is the bar for a change being done.

## Licence

The code in this repository is [MIT-licensed](LICENSE) — free to use,
modify, self-host, and build on.

**The AxeNStax name and logo are not covered by that licence.** They're
unregistered trademarks used to identify this specific project and the
official builds/services published under it. You're welcome to fork, run,
and modify the code — including for your own server or your own project —
but please don't present a fork, a modified build, or an unrelated service
as "AxeNStax," or reuse the name/logo in a way that could be mistaken for
an official release.

The art Gallery is an optional external world pack (a `.axeworld` loaded
through the normal world import); its artwork is not in this repository and is
**not** MIT-licensed.

This project is not affiliated with, endorsed by, or associated with
Mojang, Microsoft, or Minecraft. Any mention of Minecraft in this codebase
or its docs is nominative reference (compatibility, comparison, or import
tooling), not a claim of affiliation.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md), including what we won't merge, and the
[Code of Conduct](CODE_OF_CONDUCT.md).

## Security

See [SECURITY.md](SECURITY.md) for how to report a vulnerability.
