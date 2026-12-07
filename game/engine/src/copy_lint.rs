//! The ONE source of truth for the regulatory money-word lint.
//!
//! Why this exists: CLAUDE.md "Regulatory Red Lines" #4 — AxeNStax never frames
//! play as money or earning (UK FCA financial-promotion perimeter; Proof of Play
//! is an educational proof-of-work primitive, never "earn Bitcoin"). The ban was
//! enforced by a dozen hand-copied word lists (trials, packaging, Satoshi,
//! quests, loading cards, gossip, lobby copy…) that had already drifted apart:
//! only some carried `crypto`, only some `lightning`/`prize`/`cash`. Every lint
//! now imports [`BANNED_MONEY_WORDS`] from here, so a word added once is banned
//! everywhere, and no lint can quietly keep a shorter list.
//!
//! Test-only (`#[cfg(test)]` in `lib.rs`) — nothing here ships.
//!
//! ## The three tiers
//!
//! [`BANNED_MONEY_WORDS`] is the union. It is partitioned (a test pins the
//! partition, so the tiers cannot drift from the union) into:
//!
//! * [`EARNING_FRAME`] — words that frame play as earning (`earn*`, `payout*`,
//!   `prize*`, `wages`…). Banned on EVERY linted surface.
//! * [`HARD_MONEY`] — real-world money words (`money`, `wallet`, `btc`,
//!   `lightning`, `crypto`, `cash`). Banned everywhere except an explicit,
//!   reasoned allow (a negation such as "no money involved").
//! * [`CURRENCY_VOCAB`] — the in-game sat SCORE and trade verbs (`sats`,
//!   `bitcoin`, `buy`, `sell`). Banned on neutral surfaces (trials, packaging,
//!   README, lobby copy, loading cards…). Permitted on the sats-gated economy
//!   panels and in the player guide, which exist to explain that score
//!   honestly (a flat ban would forbid writing "no sats show up, no real
//!   money changes hands").
//!
//! The player guide (and the other prose surfaces above) are therefore linted at
//! [`EARNING_FRAME`] only. That is a judgement call, recorded here so it can be
//! tightened.
//!
//! [`BANNED_PHRASES`] ("work-meter", "work meter") are banned on EVERY surface
//! the lint covers: that mechanic was retired and never built, so copy must not
//! describe it as live. A line that says it is retired is the one allowance.
//!
//! ## Exceptions
//!
//! Every exception is one row in [`ALLOWS`], with a reason. A companion check
//! ([`scan`]) fails on a STALE row (one that no longer excuses anything), so
//! the list cannot rot into a blanket pass.
//!
//! ## Surfaces covered here
//!
//! * `README.md` — full union.
//! * `docs/player-guide/**/*.md`, `docs/learn-journey/**/*.md`,
//!   `docs/operators/**/*.md`, `docs/roadmap.md` and the page templates of
//!   every site (`tools/sites/*/templates/*.html`, never `claim`, never a
//!   `.venv`) — [`EARNING_FRAME`].
//! * The string literals of every `src/*_ui.rs` and `src/menu.rs` (the egui
//!   text surfaces: HUD, panels, dialogs, menus) — full union, except the
//!   sats-gated economy panels ([`ECONOMY_UI_FILES`], earning + hard money).
//!
//! Not covered: strings in `game_loop.rs` (toasts) and other non-UI modules —
//! they carry log lines and internal identifiers a word ban cannot tell apart
//! from copy; the in-game copy tables that matter (trials, Satoshi, quests,
//! gossip, loading cards, lobby, controls) have their own lints, which import
//! this list.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Words that frame play as earning. Banned on every linted surface.
pub(crate) const EARNING_FRAME: &[&str] = &[
    "earn", "earns", "earned", "earning", "earnings", "payout", "payouts", "cashback", "wages",
    "salary", "prize", "prizes",
];

/// Real-world money words.
pub(crate) const HARD_MONEY: &[&str] =
    &["btc", "crypto", "lightning", "wallet", "wallets", "money", "cash"];

/// The in-game sat score and trade verbs — legitimate only where the game
/// openly discusses its economy.
pub(crate) const CURRENCY_VOCAB: &[&str] = &["sat", "sats", "bitcoin", "bitcoins", "buy", "sell"];

/// THE list. The union of every word any money-word lint in the engine ever
/// banned. Add a word here and it is banned on every surface that imports it;
/// never remove one without an owner decision.
pub(crate) const BANNED_MONEY_WORDS: &[&str] = &[
    // EARNING_FRAME
    "earn", "earns", "earned", "earning", "earnings", "payout", "payouts", "cashback", "wages",
    "salary", "prize", "prizes",
    // HARD_MONEY
    "btc", "crypto", "lightning", "wallet", "wallets", "money", "cash",
    // CURRENCY_VOCAB
    "sat", "sats", "bitcoin", "bitcoins", "buy", "sell",
];

/// Phrases (not single words) banned on every linted surface: the deterministic
/// work-meter was retired on 2026-11-08 and never built, so copy must not
/// present it as a mechanic. Matched case-insensitively on whole words with any
/// run of non-letters read as one space, so "work-meter" and "work meter" both hit.
/// A line that says the thing is retired is excused (see [`scan`]).
pub(crate) const BANNED_PHRASES: &[&str] = &["work meter"];

/// Flatten several tiers (or any word slices) into one word list.
pub(crate) fn words_of(tiers: &[&[&'static str]]) -> Vec<&'static str> {
    tiers.iter().flat_map(|t| t.iter().copied()).collect()
}

/// Lowercased whole-word tokens: runs of letters, plus an apostrophe BETWEEN
/// letters (`don't`). A possessive also yields its stem (`bitcoin's` →
/// `bitcoin`). Digits, `_`, `/`, quotes and markdown punctuation all split, so
/// `cash_stack`, `5sats`, `'earn'` and `**earned**` tokenise as expected, and
/// `learn`, `Satoshi`, `cryptography` never match `earn`, `sat`, `crypto`.
pub(crate) fn tokenize_words(text: &str) -> HashSet<String> {
    fn flush(cur: &mut String, out: &mut HashSet<String>) {
        if cur.is_empty() {
            return;
        }
        if let Some(stem) = cur.strip_suffix("'s") {
            out.insert(stem.to_string());
        }
        out.insert(std::mem::take(cur));
    }
    let lower = text.to_lowercase();
    let chars: Vec<char> = lower.chars().collect();
    let mut out = HashSet::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if c.is_alphabetic() {
            cur.push(c);
        } else if (c == '\'' || c == '\u{2019}')
            && !cur.is_empty()
            && chars.get(i + 1).is_some_and(|n| n.is_alphabetic())
        {
            cur.push('\'');
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Which of `words` occur in `text` as whole words (in `words` order).
pub(crate) fn banned_in<'a>(text: &str, words: &[&'a str]) -> Vec<&'a str> {
    let toks = tokenize_words(text);
    words.iter().copied().filter(|w| toks.contains(*w)).collect()
}

/// Which of [`BANNED_PHRASES`] occur in `text` as whole words (any run of
/// non-letters reads as one space, case ignored: "work-meter", "Work Meter").
pub(crate) fn banned_phrases_in(text: &str) -> Vec<&'static str> {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    let flat = format!(" {} ", words.join(" "));
    BANNED_PHRASES.iter().copied().filter(|p| flat.contains(&format!(" {p} "))).collect()
}

/// One line / literal of linted text and where it came from.
pub(crate) struct Item {
    pub(crate) at: String,
    pub(crate) text: String,
}

/// A reasoned exception. It excuses ONE banned `word` on `surface`, only in
/// items whose location contains `at` and whose text contains `contains`
/// (case-insensitive). [`scan`] fails on a row that excuses nothing.
pub(crate) struct Allow {
    pub(crate) surface: &'static str,
    pub(crate) at: &'static str,
    pub(crate) word: &'static str,
    pub(crate) contains: &'static str,
    pub(crate) reason: &'static str,
}

/// Every exception to the money-word lint, in one reviewable place.
pub(crate) const ALLOWS: &[Allow] = &[
    // ── README: negations of money, not framing play as money ──────────────
    Allow {
        surface: "README.md",
        at: "",
        word: "money",
        contains: "no money involved",
        reason: "negation: 'fully fun, with no money involved at all' — says the opposite of earning",
    },
    Allow {
        surface: "README.md",
        at: "",
        word: "money",
        contains: "requires money",
        reason: "negation: 'Nothing about the game requires money' — says the opposite of earning",
    },
    // ── Player guide: negated 'payout' ─────────────────────────────────────
    Allow {
        surface: "docs/player-guide",
        at: "bitcoin-and-sats.md",
        word: "payout",
        contains: "not a payout",
        reason: "negation: the heading 'Proof of Play — real maths, not a payout' is the \
                 educational-proof-of-work framing the red lines require",
    },
    Allow {
        surface: "docs/player-guide",
        at: "trade-value.md",
        word: "payout",
        contains: "not a payout",
        reason: "negation: the Genesis celebration is 'a one-time celebration, not a payout'",
    },
    // ── Roadmap + site page templates: denials of earning ──────────────────
    Allow {
        surface: "docs/roadmap.md",
        at: "",
        word: "earning",
        contains: "never appears as an earning mechanic",
        reason: "negation: the compliance bullet says Proof of Play 'never appears as an earning \
                 mechanic' (and names the earning words the tests guard)",
    },
    Allow {
        surface: "site templates",
        at: "project/templates/roadmap.html",
        word: "earning",
        contains: "never an earning mechanic",
        reason: "negation: 'Proof of Play is an educational proof-of-work primitive, never an \
                 earning mechanic'",
    },
    Allow {
        surface: "site templates",
        at: "project/templates/roadmap.html",
        word: "earning",
        contains: "<h3>No earning</h3>",
        reason: "negation: the roadmap card heading 'No earning' introduces the line that nothing \
                 in the game converts to sats",
    },
    // ── Moonshot Phase A founding-myth lore (in-fiction, not real money) ───
    // docs/superpowers/specs/2026-06-22-moonshot-phase-a-theme-capture-build-spec.md:
    // diamonds are the world's "old money" in the fiction (Diamond Age ->
    // Genesis / Satori). Neither line mentions Bitcoin, sats or earning, and the
    // spec mandates the gossip line verbatim; villager::tests pins both strings.
    Allow {
        surface: "loading cards",
        at: "The Age of Diamonds",
        word: "money",
        contains: "the old money",
        reason: "Moonshot Phase A lore card: diamonds are the fiction's 'old money'; no real-money, \
                 Bitcoin or earning claim",
    },
    Allow {
        surface: "villager gossip",
        at: "Diamonds buy less bread",
        word: "buy",
        contains: "Diamonds buy less bread",
        reason: "Moonshot Phase A gossip line mandated verbatim by the spec: in-fiction diamond \
                 debasement, hints at drift without changing any mechanic",
    },
    // ── HUD: the sats-gated Reserve gauge + Fund dialog ────────────────────
    // These three functions are drawn ONLY when `economy::sats_ui_visible`
    // (a Bitcoin-enabled server AND the guardian flag) — see the call sites in
    // game_loop.rs ("Audit 2026-09-27", "Review W4 S4"). Never on web, never by
    // default. Their copy may name the in-game sat score; the lint still bans
    // every other money word in them.
    Allow {
        surface: "egui UI literals",
        at: "fn mining_rate_text",
        word: "sats",
        contains: "sats",
        reason: "Reserve gauge rate line — sats-gated (economy::sats_ui_visible)",
    },
    Allow {
        surface: "egui UI literals",
        at: "fn draw_reserve_gauge",
        word: "sats",
        contains: "sats",
        reason: "Reserve gauge sat counter — sats-gated (economy::sats_ui_visible)",
    },
    Allow {
        surface: "egui UI literals",
        at: "fn draw_fund_dialog",
        word: "sats",
        contains: "sats",
        reason: "Fund-the-Reserve dialog amounts and split — sats-gated (economy::sats_ui_visible)",
    },
];

/// `Err` listing every un-excused hit of `words` in `items`, and every STALE
/// allow row for `surface`; `Ok` when the surface is clean.
pub(crate) fn scan(surface: &str, items: &[Item], words: &[&str]) -> Result<(), String> {
    let allows: Vec<&Allow> = ALLOWS.iter().filter(|a| a.surface == surface).collect();
    let mut used = vec![false; allows.len()];
    let mut problems: Vec<String> = Vec::new();
    for it in items {
        let lower = it.text.to_lowercase();
        for word in banned_in(&it.text, words) {
            let mut excused = false;
            for (k, a) in allows.iter().enumerate() {
                if a.word == word
                    && it.at.contains(a.at)
                    && lower.contains(&a.contains.to_lowercase())
                {
                    used[k] = true;
                    excused = true;
                }
            }
            if !excused {
                let shown: String = it.text.chars().take(120).collect();
                problems.push(format!("  {} — banned word {word:?}: {shown}", it.at));
            }
        }
    }
    for it in items {
        for phrase in banned_phrases_in(&it.text) {
            // The one allowance: a line that says the mechanic is retired.
            if it.text.to_lowercase().contains("retired") {
                continue;
            }
            let shown: String = it.text.chars().take(120).collect();
            problems.push(format!(
                "  {} — banned phrase {phrase:?} (retired mechanic; a line may name it only to say it is retired): {shown}",
                it.at
            ));
        }
    }
    for (k, a) in allows.iter().enumerate() {
        if !used[k] {
            problems.push(format!(
                "  STALE ALLOW (surface {surface:?}, at {:?}, word {:?}, contains {:?}) excuses \
                 nothing — delete the row from copy_lint::ALLOWS",
                a.at, a.word, a.contains
            ));
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "money-word lint failed on {surface:?} (CLAUDE.md \"Regulatory Red Lines\" #4 — play is \
             never framed as money or earning; Proof of Play is educational proof-of-work). Reword \
             the copy sovereignty-first; if a hit is a genuine negation, add a reasoned row to \
             copy_lint::ALLOWS.\n{}",
            problems.join("\n")
        ))
    }
}

// ─── Repo access ─────────────────────────────────────────────────────────

fn manifest_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Read a repo-relative file; a moved or renamed file must fail LOUDLY, never
/// silently pass an empty scan.
pub(crate) fn read_repo_file(rel: &str) -> String {
    let path = manifest_dir().join("../..").join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "copy_lint: cannot read {} ({e}). If the surface moved, update the lint's path — \
             do not delete the lint.",
            path.display()
        )
    })
}

/// Every `*.md` under a repo-relative directory, recursively, sorted.
fn markdown_files_under(rel_dir: &str) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let rd = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("copy_lint: cannot list {} ({e})", dir.display()));
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "md") {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(&manifest_dir().join("../..").join(rel_dir), &mut out);
    out.sort();
    out
}

/// One [`Item`] per non-empty line of a markdown text.
fn markdown_items(label: &str, raw: &str) -> Vec<Item> {
    raw.lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .map(|(i, l)| Item { at: format!("{label}:{}", i + 1), text: l.to_string() })
        .collect()
}

// ─── Rust string-literal extraction (the egui text surfaces) ─────────────

/// Cut `src` at its test module (`#[cfg(test)]` directly followed by an inline
/// `mod .. {`), so test fixtures that name banned words on purpose are never
/// linted. A test module declared in its own file (`#[cfg(test)] mod x;`, as
/// `hosted_server.rs` declares several at its top) is not the cut: the file's
/// code after it is still linted (S12a fix-2: the far host's inline JoinReject
/// reasons were not reached).
fn without_test_module(src: &str) -> &str {
    let mut offset = 0;
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    for (i, line) in lines.iter().enumerate() {
        if line.trim() == "#[cfg(test)]" {
            let next = lines[i + 1..].iter().map(|l| l.trim()).find(|l| !l.is_empty());
            if next.is_some_and(|n| {
                (n.starts_with("mod ") || n.starts_with("pub mod ") || n.starts_with("pub(crate) mod "))
                    && !n.split("//").next().unwrap_or(n).trim_end().ends_with(';')
            }) {
                return &src[..offset];
            }
        }
        offset += line.len();
    }
    src
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Every string literal in Rust source `src` (non-test code only), with its
/// line and enclosing `fn`. Comments are skipped; `\`-newline continuations
/// are joined the way rustc joins them; raw strings are handled; char
/// literals and lifetimes are told apart. Good enough to lint copy, not a
/// parser.
pub(crate) fn rust_string_literals(file: &str, src: &str) -> Vec<Item> {
    let src = without_test_module(src);
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1usize;
    let mut func = String::from("-");
    while i < c.len() {
        match c[i] {
            '\n' => {
                line += 1;
                i += 1;
            }
            '/' if c.get(i + 1) == Some(&'/') => {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            }
            '/' if c.get(i + 1) == Some(&'*') => {
                let mut depth = 1;
                i += 2;
                while i < c.len() && depth > 0 {
                    if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                        depth += 1;
                        i += 2;
                    } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                        depth -= 1;
                        i += 2;
                    } else {
                        if c[i] == '\n' {
                            line += 1;
                        }
                        i += 1;
                    }
                }
            }
            'f' if c.get(i + 1) == Some(&'n')
                && c.get(i + 2) == Some(&' ')
                && (i == 0 || !is_ident(c[i - 1])) =>
            {
                let mut j = i + 3;
                let mut name = String::new();
                while j < c.len() && is_ident(c[j]) {
                    name.push(c[j]);
                    j += 1;
                }
                if !name.is_empty() {
                    func = name;
                }
                i = j;
            }
            'r' if (i == 0 || !is_ident(c[i - 1]) || (c[i - 1] == 'b' && (i < 2 || !is_ident(c[i - 2]))))
                && {
                    let mut j = i + 1;
                    while c.get(j) == Some(&'#') {
                        j += 1;
                    }
                    c.get(j) == Some(&'"')
                } =>
            {
                let mut hashes = 0;
                let mut j = i + 1;
                while c.get(j) == Some(&'#') {
                    hashes += 1;
                    j += 1;
                }
                j += 1; // opening quote
                let start_line = line;
                let mut text = String::new();
                while j < c.len() {
                    if c[j] == '"' && (0..hashes).all(|k| c.get(j + 1 + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    if c[j] == '\n' {
                        line += 1;
                    }
                    text.push(c[j]);
                    j += 1;
                }
                out.push(Item { at: format!("{file}:{start_line} (fn {func})"), text });
                i = j;
            }
            '"' => {
                let start_line = line;
                let mut text = String::new();
                i += 1;
                while i < c.len() && c[i] != '"' {
                    if c[i] == '\\' {
                        match c.get(i + 1) {
                            Some('\n') => {
                                // line continuation: drop the newline and the
                                // indentation that follows it
                                line += 1;
                                i += 2;
                                while i < c.len() && c[i].is_whitespace() {
                                    if c[i] == '\n' {
                                        line += 1;
                                    }
                                    i += 1;
                                }
                            }
                            Some('u') => {
                                i += 2;
                                while i < c.len() && c[i] != '}' {
                                    i += 1;
                                }
                                i += 1;
                                text.push('?');
                            }
                            Some('x') => {
                                i += 4;
                                text.push('?');
                            }
                            Some('n') | Some('t') | Some('r') | Some('0') => {
                                text.push(' ');
                                i += 2;
                            }
                            Some(&other) => {
                                text.push(other);
                                i += 2;
                            }
                            None => i += 1,
                        }
                    } else {
                        if c[i] == '\n' {
                            line += 1;
                        }
                        text.push(c[i]);
                        i += 1;
                    }
                }
                i += 1; // closing quote
                out.push(Item { at: format!("{file}:{start_line} (fn {func})"), text });
            }
            '\'' => {
                if c.get(i + 1) == Some(&'\\') {
                    // escaped char literal: '\n', '\'', '\u{..}'
                    i += 3;
                    while i < c.len() && c[i] != '\'' {
                        i += 1;
                    }
                    i += 1;
                } else if c.get(i + 2) == Some(&'\'') {
                    i += 3; // 'x' — including '"'
                } else {
                    i += 1; // a lifetime
                }
            }
            _ => i += 1,
        }
    }
    out
}

// ─── Surfaces linted here ────────────────────────────────────────────────

/// Sats-gated economy panels: the shop / trade / tip UIs, drawn only when
/// `economy::sats_ui_visible`. They name the in-game sat score and the trade
/// verbs by design, so they are linted at earning + hard money. Every OTHER
/// `*_ui.rs` (and `menu.rs`) is linted at the full union.
const ECONOMY_UI_FILES: &[&str] = &[
    "auction_ui.rs",
    "bazaar_ui.rs",
    "bounty_ui.rs",
    "commission_ui.rs",
    "market_hub_ui.rs",
    "plan_ui.rs",
    "repair_ui.rs",
    "tip_jar_ui.rs",
    "vendor_ui.rs",
    "village_bell_ui.rs",
];

/// Other source files that hold text a player reads but are not `*_ui.rs`: the
/// export refusal line (`world_export.rs`), shown by every caller of the funnel.
/// Tier 3 S1 (spec §11.4): the Places' player strings live outside `*_ui.rs`, so each file is
/// added here by name: Satoshi's lines, the joined client's Places, the Hearth glue and wire, the
/// edge toasts and the fed glue.
const OTHER_TEXT_FILES: &[&str] = &[
    "world_export.rs",
    "satoshi.rs",
    "places_client.rs",
    "places_edge.rs",
    "places_fed.rs",
    "places_wire.rs",
    "hearth_game.rs",
    "hearth_wire.rs",
    // Tier 3 S5 (review of the S5 diff, m12): the crafting catalogue's cards (the Bloomery's among them).
    "crafting_catalogue.rs",
    // Tier 3 S6a: the keep's admission refusals and the copy's refusals.
    "plan_keep.rs",
    "plan_copy.rs",
    // Tier 3 S12a (J4): the Gate's lines, outside `gate_travel_ui.rs`: the lamp's and the departure's
    // refusals (D2, D4, D9 to D11), the crossing and the way home (D8, D9), the visitor's hover line (D5),
    // the far host's refusal (D6), and the joins' and limits' lines the departure and the crossing show
    // (S10a's, D1), and the join's failures the Travelling screen shows (`failure_copy`). Pinned by
    // `every_gate_line_is_reached_by_the_lint`.
    "gate_travel.rs",
    "gate_travel_game.rs",
    "gate_lamp.rs",
    "gates.rs",
    "join_rules.rs",
    "online_prep.rs",
    "online_join.rs",
    "capability.rs",
    "persona_gate.rs",
    // Tier 3 S12a (m9): the generic lines that also reach the Travelling screen as a crossing's reason:
    // the connection's own failures, and the far host's ordinary refusals (its JoinReject reasons and the
    // access policy's).
    "remote_client.rs",
    "hosted_server.rs",
    "access_policy.rs",
];

/// Tier 3 S1: every non-test file of `src/places/` (the Hearth's toasts and the like), scanned as
/// `places/<name>`. The test files (`tests*.rs`) hold fixtures, not copy.
fn places_dir_files() -> Vec<(String, String)> {
    let dir = manifest_dir().join("src").join("places");
    let rd = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("copy_lint: cannot list {} ({e})", dir.display()));
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (name.ends_with(".rs") && !name.starts_with("tests")).then(|| {
                let text = std::fs::read_to_string(e.path())
                    .unwrap_or_else(|err| panic!("copy_lint: cannot read places/{name} ({err})"));
                (format!("places/{name}"), text)
            })
        })
        .collect()
}

/// Every egui text-surface source file: `src/*_ui.rs`, `src/menu.rs` and the
/// files in [`OTHER_TEXT_FILES`].
fn ui_source_files() -> Vec<(String, String)> {
    let dir = manifest_dir().join("src");
    let rd = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("copy_lint: cannot list {} ({e})", dir.display()));
    let mut files: Vec<(String, String)> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            (name.ends_with("_ui.rs") || name == "menu.rs" || OTHER_TEXT_FILES.contains(&name.as_str())).then(|| {
                let text = std::fs::read_to_string(e.path())
                    .unwrap_or_else(|err| panic!("copy_lint: cannot read {name} ({err})"));
                (name, text)
            })
        })
        .collect();
    files.extend(places_dir_files());
    files.sort();
    files
}

#[test]
fn readme_has_no_money_or_earning_words() {
    let items = markdown_items("README.md", &read_repo_file("README.md"));
    assert!(items.len() > 20, "README.md scan covered almost nothing — wrong path?");
    scan("README.md", &items, BANNED_MONEY_WORDS).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn player_guide_never_frames_play_as_earning() {
    let files = markdown_files_under("docs/player-guide");
    assert!(files.len() > 30, "player-guide scan found {} files — wrong path?", files.len());
    let mut items = Vec::new();
    for f in &files {
        let raw = std::fs::read_to_string(f)
            .unwrap_or_else(|e| panic!("copy_lint: cannot read {} ({e})", f.display()));
        let label = f.strip_prefix(manifest_dir().join("../..")).unwrap_or(f).display().to_string();
        items.extend(markdown_items(&label, &raw));
    }
    scan("docs/player-guide", &items, EARNING_FRAME).unwrap_or_else(|e| panic!("{e}"));
}

/// One [`Item`] per non-empty line of every `*.md` under `rel_dir`.
fn markdown_dir_items(rel_dir: &str) -> (usize, Vec<Item>) {
    let files = markdown_files_under(rel_dir);
    let mut items = Vec::new();
    for f in &files {
        let raw = std::fs::read_to_string(f)
            .unwrap_or_else(|e| panic!("copy_lint: cannot read {} ({e})", f.display()));
        let label = f.strip_prefix(manifest_dir().join("../..")).unwrap_or(f).display().to_string();
        items.extend(markdown_items(&label, &raw));
    }
    (files.len(), items)
}

#[test]
fn learn_journey_never_frames_play_as_earning() {
    let (n, items) = markdown_dir_items("docs/learn-journey");
    assert!(n > 15, "learn-journey scan found {n} files — wrong path?");
    scan("docs/learn-journey", &items, EARNING_FRAME).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn operator_docs_never_frame_play_as_earning() {
    let (n, items) = markdown_dir_items("docs/operators");
    assert!(n >= 4, "operators scan found {n} files — wrong path?");
    scan("docs/operators", &items, EARNING_FRAME).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn roadmap_never_frames_play_as_earning() {
    let items = markdown_items("docs/roadmap.md", &read_repo_file("docs/roadmap.md"));
    assert!(items.len() > 50, "roadmap scan covered almost nothing — wrong path?");
    scan("docs/roadmap.md", &items, EARNING_FRAME).unwrap_or_else(|e| panic!("{e}"));
}

/// Every `tools/sites/*/templates/*.html`, one [`Item`] per non-empty line.
/// `claim` is deliberately isolated (never linted, never linked), and a
/// `.venv` is never walked: only the `templates` folder of each site is read.
fn site_template_items() -> (usize, Vec<Item>) {
    let sites = manifest_dir().join("../../tools/sites");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&sites)
        .unwrap_or_else(|e| panic!("copy_lint: cannot list {} ({e})", sites.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "claim" && n != ".venv"))
        .collect();
    dirs.sort();
    let mut files = Vec::new();
    for d in dirs {
        let templates = d.join("templates");
        let Ok(rd) = std::fs::read_dir(&templates) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().is_some_and(|x| x == "html") {
                files.push(p);
            }
        }
    }
    files.sort();
    let mut items = Vec::new();
    for f in &files {
        let raw = std::fs::read_to_string(f)
            .unwrap_or_else(|e| panic!("copy_lint: cannot read {} ({e})", f.display()));
        let label = f.strip_prefix(manifest_dir().join("../..")).unwrap_or(f).display().to_string();
        items.extend(markdown_items(&label, &raw));
    }
    (files.len(), items)
}

#[test]
fn site_templates_never_frame_play_as_earning() {
    let (n, items) = site_template_items();
    assert!(n >= 25, "site template scan found {n} files — wrong path?");
    assert!(
        items.iter().all(|i| !i.at.contains("tools/sites/claim/") && !i.at.contains(".venv")),
        "the claim site and any .venv are never linted"
    );
    scan("site templates", &items, EARNING_FRAME).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn egui_ui_literals_have_no_money_or_earning_words() {
    let files = ui_source_files();
    assert!(files.len() > 25, "UI source scan found {} files — wrong path?", files.len());
    let names: Vec<&str> = files.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names.contains(&"hud_ui.rs") && names.contains(&"menu.rs"));
    for econ in ECONOMY_UI_FILES {
        assert!(names.contains(econ), "ECONOMY_UI_FILES names {econ}, which no longer exists");
    }
    let mut strict = Vec::new();
    let mut economy = Vec::new();
    for (name, text) in &files {
        let lits = rust_string_literals(name, text);
        if ECONOMY_UI_FILES.contains(&name.as_str()) {
            economy.extend(lits);
        } else {
            strict.extend(lits);
        }
    }
    assert!(strict.len() > 500, "only {} UI literals scanned — extractor broken?", strict.len());
    // The UI literals share one surface name so its ALLOWS rows are checked
    // for staleness across both passes.
    let strict_result = scan("egui UI literals", &strict, BANNED_MONEY_WORDS);
    let economy_result =
        scan("egui economy panels", &economy, &words_of(&[EARNING_FRAME, HARD_MONEY]));
    let errs: Vec<String> = [strict_result, economy_result].into_iter().filter_map(Result::err).collect();
    assert!(errs.is_empty(), "{}", errs.join("\n\n"));
}

/// Words player copy about a Place never uses (T §12, the plan's copy rule): "abundance",
/// "scarcity", "economy", "anonymous", "untraceable", and "safe" or "harmed" of a place (it says
/// "quiet nights"; identifiers such as `safe_at` are not string literals and stay).
pub(crate) const PLACE_COPY_BANNED: &[&str] =
    &["abundance", "scarcity", "economy", "anonymous", "untraceable", "safe", "safely", "harmed"];

#[test]
fn the_places_copy_never_uses_the_words_the_spec_bans() {
    let files = ui_source_files();
    let mut items = Vec::new();
    for (name, text) in &files {
        let places_copy = name.starts_with("places/")
            || ["satoshi.rs", "places_client.rs", "places_edge.rs", "places_fed.rs", "places_wire.rs", "hearth_game.rs", "hearth_wire.rs", "hearth_ui.rs", "tally_ui.rs", "site_board_ui.rs", "power_ui.rs", "crafting_catalogue.rs"]
                .contains(&name.as_str());
        if places_copy {
            items.extend(rust_string_literals(name, text));
        }
    }
    assert!(items.len() > 40, "only {} Places literals scanned: the file list is wrong", items.len());
    scan("places copy", &items, PLACE_COPY_BANNED).unwrap_or_else(|e| panic!("{e}"));
}

#[test]
fn the_places_files_are_on_the_lint_list() {
    let names: Vec<String> = ui_source_files().into_iter().map(|(n, _)| n).collect();
    for want in ["satoshi.rs", "places_client.rs", "places_edge.rs", "places_wire.rs", "hearth_game.rs", "hearth_wire.rs", "hearth_ui.rs", "tally_ui.rs", "places/hearth.rs", "places/standing.rs", "crafting_catalogue.rs", "site_board_ui.rs", "power_ui.rs"] {
        assert!(names.iter().any(|n| n == want), "{want} is not scanned by the money-word lint");
    }
    assert!(names.iter().all(|n| !n.starts_with("places/tests")), "test fixtures are not copy");
}

/// Tier 3 S12a (J4) — every line a player reads of the Gate is scanned by the money-word lint above: the
/// lamp's lines (D2, D4, D9, D10, D11) and the departure's other refusals (the D1 joins and limits, signed
/// in), the crossing's (D1 at `Ready`, D9) and the way home's (D8), the far host's refusal (D6), the Travelling
/// screen and the arch window (D13), the visitor's hover line (D5), and the railway limit's words. Each is
/// taken from its constant and must be the text of a literal the lint scanned (so a line moved to an unscanned
/// file fails here); the two blocks' names, which live in the registry, are scanned here too.
#[test]
fn every_gate_line_is_reached_by_the_lint() {
    use crate::{gate_travel as t, gate_travel_ui as ui, join_rules as j};
    let scanned: HashSet<String> =
        ui_source_files().iter().flat_map(|(name, text)| rust_string_literals(name, text)).map(|i| i.text).collect();
    let blocked = crate::access_policy::reject_reason(crate::access_policy::AccessReject::Blocked);
    let lines = [
        // The lamp and the departure (D2, D4, D9, D10, D11; D1's joins and limits; signed in).
        t::NO_KEY_YET,
        t::HOSTING_OTHERS,
        t::SCREEN_GUESTS,
        t::WORLD_MOVED,
        t::NEEDS_RUN_UP,
        t::ONE_LINE,
        j::NO_RAILWAY,
        j::HOST_NOT_A_FRIEND,
        j::NEEDS_TURN_ON,
        j::NO_PLAY_ELSEWHERE,
        crate::persona_gate::CONTACT_NEEDS_YES,
        crate::online_prep::NOT_SIGNED_IN,
        crate::online_prep::NO_ONLINE_KEY,
        // The far host's ordinary refusals, which a crossing shows as its reason too (m9).
        blocked.as_str(),
        // One inline line each of the connection's failures (`remote_client.rs`) and of the far host's
        // JoinReject reasons (`hosted_server.rs`): their files are scanned (fix-1 mutation 22).
        "Personal state wasn't received and applied in time.",
        "A signed-in player is needed.",
        // The crossing at `Ready` (D1 c), its failure and the way home (D8, D9).
        j::SIGN_IN_CHANGED,
        j::NOT_WHO_YOU_CALLED,
        t::LINE_CLOSED,
        t::IN_YOUR_LIST,
        // The far host's refusal (D6) and the visitor's hover line (D5).
        crate::gates::NO_LINE,
        crate::gate_lamp::A_LINE_ELSEWHERE,
        // The Travelling screen and the arch window (D9, D13).
        ui::TRAVELLING,
        ui::RIDING_TO,
        ui::CANCEL,
        ui::GO_BACK,
        ui::CLOSE,
        ui::ARCH_TITLE,
        ui::SET_A_LINE,
        ui::CLEAR_THE_LINE,
        ui::NO_LINE_SET,
        ui::LINE_TO,
        ui::LAMP_GREEN,
        ui::NO_CONTACTS,
        ui::DONE,
        // The limit's words in the Grown-up panel.
        crate::capability::Limit::Railway.line(),
    ];
    for line in lines {
        assert!(scanned.contains(line), "{line:?} is not reached by the money-word lint: add its file to OTHER_TEXT_FILES");
    }
    let reg = crate::block::BlockRegistry::new();
    let names: Vec<Item> = [crate::block::GATE_ARCH, crate::block::SIGNAL_LAMP]
        .into_iter()
        .map(|id| item("block registry", &crate::item::Item::Block(id).name(&reg)))
        .collect();
    assert_eq!(names.iter().map(|i| i.text.as_str()).collect::<Vec<_>>(), ["Gate Arch", "Signal Lamp"]);
    scan("Gate block names", &names, BANNED_MONEY_WORDS).unwrap_or_else(|e| panic!("{e}"));
}

/// Tier 3 S8a — every line a player reads of the Gas Works carries no money word: its hover (a local seat's
/// powered and unpowered lines, a joiner's line) and its name as the registry and the recipe card give it.
/// The hover line must be a literal the file lint scans, so moving it to an unscanned file fails here.
#[test]
fn gas_works_copy_has_no_money_word() {
    let scanned: HashSet<String> =
        ui_source_files().iter().flat_map(|(name, text)| rust_string_literals(name, text)).map(|i| i.text).collect();
    assert!(scanned.contains(crate::power_ui::GAS_WORKS_LINE), "the Gas Works hover line is not reached by the file lint");
    let mut items: Vec<Item> = [Some(true), Some(false), None]
        .into_iter()
        .map(|p| item("power_ui gas_works_hover_text", &crate::power_ui::gas_works_hover_text(p)))
        .collect();
    let reg = crate::block::BlockRegistry::new();
    let name = crate::item::Item::Block(crate::block::GAS_WORKS).name(&reg);
    assert_eq!(name, "Gas Works");
    items.push(item("block registry", &name));
    let card = crate::crafting_catalogue::all_cards()
        .iter()
        .find(|r| matches!(r.output.item, crate::item::Item::Block(b) if b == crate::block::GAS_WORKS))
        .expect("the Gas Works card");
    items.push(item("recipe card", &card.output.item.name(&reg)));
    scan("Gas Works copy", &items, BANNED_MONEY_WORDS).unwrap_or_else(|e| panic!("{e}"));
}

// ─── The lint's own tests: it must bite ─────────────────────────────────

fn item(at: &str, text: &str) -> Item {
    Item { at: at.to_string(), text: text.to_string() }
}

#[test]
fn the_tiers_partition_the_union_exactly() {
    let mut tiers: Vec<&str> = Vec::new();
    for t in [EARNING_FRAME, HARD_MONEY, CURRENCY_VOCAB] {
        tiers.extend_from_slice(t);
    }
    let tier_set: HashSet<&str> = tiers.iter().copied().collect();
    assert_eq!(tier_set.len(), tiers.len(), "a word sits in two tiers");
    let union: HashSet<&str> = BANNED_MONEY_WORDS.iter().copied().collect();
    assert_eq!(union.len(), BANNED_MONEY_WORDS.len(), "BANNED_MONEY_WORDS repeats a word");
    assert_eq!(tier_set, union, "BANNED_MONEY_WORDS and the tiers must hold exactly the same words");
    // Never drop a word: the union of every list the engine had before this
    // module existed (trials/packaging/scenario, Satoshi, quest, loading,
    // gossip, lobby, controls, contacts).
    for legacy in [
        "sats", "bitcoin", "btc", "earn", "earning", "earned", "payout", "payouts", "wallet",
        "money", "cash", "cashback", "prize", "prizes", "sell", "buy", "lightning", "wages",
        "salary", "sat", "bitcoins", "earns", "earnings", "wallets", "crypto",
    ] {
        assert!(union.contains(legacy), "the shared list lost {legacy:?}");
    }
    assert_eq!(BANNED_MONEY_WORDS.len(), 25);
}

#[test]
fn tokenizer_matches_whole_words_only() {
    let t = tokenize_words("Learn about Satoshi's cryptography; 'earn' + **earned** 5sats cash_stack");
    for yes in ["earn", "earned", "sats", "cash", "stack", "satoshi", "satoshi's"] {
        assert!(t.contains(yes), "expected token {yes:?}");
    }
    for no in ["sat", "crypto", "satoshi'", "earn'"] {
        assert!(!t.contains(no), "unexpected token {no:?}");
    }
    assert!(banned_in("Bitcoin's price", BANNED_MONEY_WORDS).contains(&"bitcoin"));
    assert!(banned_in("She sat down to learn.", &["earn"]).is_empty());
}

#[test]
fn scan_bites_on_a_banned_word_and_honours_a_reasoned_allow() {
    // The README allow rows are real: the two negation lines pass, but a
    // different 'money' line on the same surface is still a violation.
    let bad = [
        item("README.md:1", "fully fun, with no money involved at all"),
        item("README.md:2", "Nothing about the game requires money"),
        item("README.md:3", "Mine to earn money"),
    ];
    let err = scan("README.md", &bad, BANNED_MONEY_WORDS).expect_err("must reject 'earn money'");
    assert!(err.contains("README.md:3") && err.contains("\"earn\"") && err.contains("\"money\""));
    assert!(!err.contains("README.md:1"), "an allowed line must not be reported");
}

#[test]
fn the_work_meter_is_a_banned_phrase_unless_the_line_says_it_is_retired() {
    for hit in ["The work-meter fills as you mine.", "your Work Meter", "a work\u{2011}meter"] {
        assert_eq!(banned_phrases_in(hit), ["work meter"], "{hit:?}");
    }
    assert!(banned_phrases_in("a network meter, a workmeter").is_empty());
    let bad = [
        item("x.md:1", "Proof of Play fills a work-meter."),
        item("x.md:2", "The work-meter was retired on 2026-11-08 and never built."),
    ];
    let err = scan("fake surface", &bad, EARNING_FRAME).expect_err("a live work-meter is banned");
    assert!(err.contains("x.md:1") && err.contains("banned phrase"));
    assert!(!err.contains("x.md:2"), "a line that says it is retired is allowed");
}

#[test]
fn scan_flags_a_stale_allow() {
    let clean = [item("README.md:1", "nothing to see here")];
    let err = scan("README.md", &clean, BANNED_MONEY_WORDS).expect_err("unused allows are stale");
    assert!(err.contains("STALE ALLOW"));
}

#[test]
fn every_allow_row_has_a_reason_and_a_real_word() {
    for a in ALLOWS {
        assert!(a.reason.trim().len() > 20, "allow row {:?}/{:?} needs a real reason", a.surface, a.contains);
        assert!(BANNED_MONEY_WORDS.contains(&a.word), "allow row names {:?}, not a banned word", a.word);
        assert!(!a.contains.is_empty(), "allow row for {:?} must pin the text it excuses", a.word);
    }
}

#[test]
fn literal_extractor_reads_what_the_player_reads() {
    let src = r##"
// a comment about earn and "bitcoin"
/* block "sats" */
fn shown() {
    let a = "plain 'earn' text";
    let b = "joined \
             across lines";
    let q = '"'; // a char literal must not open a string
    let r = r#"raw "quoted" money"#;
    let url = "https://example.test/wallet";
    fn inner<'a>(x: &'a str) -> &'a str { x }
}
#[cfg(test)]
mod tests {
    #[test]
    fn t() { let _ = "test fixture mentions sats"; }
}
"##;
    let lits = rust_string_literals("x.rs", src);
    let texts: Vec<&str> = lits.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(
        texts,
        ["plain 'earn' text", "joined across lines", "raw \"quoted\" money", "https://example.test/wallet"]
    );
    assert!(lits.iter().all(|l| l.at.contains("fn shown")), "{:?}", lits.iter().map(|l| &l.at).collect::<Vec<_>>());
    assert_eq!(lits[0].at, "x.rs:5 (fn shown)");
}

#[test]
fn ui_scan_bites_on_a_banned_literal() {
    let src = "fn draw() { ui.label(\"You earn yours by playing\"); }\n";
    let items = rust_string_literals("fake_ui.rs", src);
    let err = scan("fake surface", &items, BANNED_MONEY_WORDS).expect_err("'earn' in a label");
    assert!(err.contains("fake_ui.rs:1") && err.contains("\"earn\""));
}

/// S12a fix-2 — the lint stops at a file's inline test module, never at a test module declared in its own
/// file: what follows such a declaration is still linted.
#[test]
fn a_test_module_in_its_own_file_does_not_end_the_lint() {
    let src = "#[cfg(test)]\nmod pack_tests;\n#[cfg(test)]\nmod shelf_tests; // a note\nfn f() { g(\"after the declaration\"); }\n#[cfg(test)]\nmod tests {\n    fn t() { h(\"a fixture\"); }\n}\n";
    let texts: Vec<String> = rust_string_literals("fake.rs", src).into_iter().map(|i| i.text).collect();
    assert_eq!(texts, vec!["after the declaration".to_string()]);
}
