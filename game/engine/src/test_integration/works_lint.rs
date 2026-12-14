//! Tier 3 S9-1 — Great Work authoring guardrails, modelled on `trials_lint`.
//!
//! The bundled Work definitions (`assets/works/*.json`) and their stage Plans are data a later session (or a
//! weaker model) will add to. Every check below turns a silent authoring mistake into a loud failure: a field
//! this build does not know (it would be dropped at run time), a step that can never complete (more hands or
//! sockets than the rules allow), a socket the Plan fills, a Work with no gift, a money word or "safe" in player
//! text (T §12), and a persona read under `works/` (a Work belongs to a place, never a person: the plan's §3).
//!
//! Each check is a pure function returning `Result<(), String>`, with a `works_lint_fails_*` test that hands it a
//! known-bad fixture: a lint never seen to fail is not a guardrail.

use crate::copy_lint::{banned_in, BANNED_MONEY_WORDS, PLACE_COPY_BANNED};
use crate::plan::PlanData;
use crate::works::def::{self, GiftKind, StepDef, WorkCell, WorkDef, MAX_HANDS, MAX_SOCKETS, MAX_STAGE_SIDE};

/// The identifiers no file under `works/` may name outside a comment.
const PERSONA_READS: &[&str] = &["Stamp::now", "current_owner_pubkey"];

// ── Fixtures ──────────────────────────────────────────────────────────────

fn lighthouse_json() -> &'static str {
    def::WORK_SOURCES.iter().find(|(n, _)| *n == "lighthouse").expect("bundled").1
}

fn lighthouse() -> WorkDef {
    serde_json::from_str(lighthouse_json()).expect("the Lighthouse parses")
}

fn bundled_plans(name: &str) -> Option<PlanData> {
    def::stage_plan(name)
}

// ── The checks ────────────────────────────────────────────────────────────

/// Every key in the source JSON survives a round trip through `WorkDef` (serde drops a field it does not know,
/// so a typo'd field would silently do nothing). Objects are compared key by key, recursively.
fn check_no_unknown_fields(name: &str, json: &str) -> Result<(), String> {
    let raw: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("{name}: not JSON: {e}"))?;
    let parsed: WorkDef = serde_json::from_value(raw.clone()).map_err(|e| format!("{name}: does not parse ({e}): an unknown step kind or a wrong type"))?;
    let back = serde_json::to_value(&parsed).expect("a WorkDef serialises");
    fn walk(path: &str, a: &serde_json::Value, b: &serde_json::Value, out: &mut Vec<String>) {
        match (a, b) {
            (serde_json::Value::Object(a), serde_json::Value::Object(b)) => {
                for (k, v) in a {
                    match b.get(k) {
                        Some(w) => walk(&format!("{path}.{k}"), v, w, out),
                        None => out.push(format!("{path}.{k}")),
                    }
                }
            }
            (serde_json::Value::Array(a), serde_json::Value::Array(b)) => {
                for (i, (v, w)) in a.iter().zip(b).enumerate() {
                    walk(&format!("{path}[{i}]"), v, w, out);
                }
            }
            _ => {}
        }
    }
    let mut unknown = Vec::new();
    walk(name, &raw, &back, &mut unknown);
    if unknown.is_empty() { Ok(()) } else { Err(format!("unknown field(s), dropped at run time: {}", unknown.join(", "))) }
}

/// A cell relative to the stone, in a stage Plan placed at `offset`: the Plan's cell, if inside its volume.
fn in_stage(cell: WorkCell, offset: WorkCell, plan: &PlanData) -> Option<(u8, u8, u8)> {
    let r = [cell[0] - offset[0], cell[1] - offset[1], cell[2] - offset[2]];
    let dims = [i16::from(plan.width), i16::from(plan.height), i16::from(plan.depth)];
    (0..3).all(|i| (0..dims[i]).contains(&r[i])).then(|| (r[0] as u8, r[1] as u8, r[2] as u8))
}

fn filled(plan: &PlanData, (x, y, z): (u8, u8, u8)) -> Option<crate::block::BlockId> {
    plan.cells.iter().find(|c| (c.rx, c.ry, c.rz) == (x, y, z)).map(|c| c.block_id)
}

/// A mixed-up gift or an id outside the fixed WorkView slots quietly does nothing at run time.
fn check_gifts(w: &WorkDef) -> Result<(), String> {
    let Some((lesser, full)) = w.gift_lesser.as_ref().zip(w.gift_full.as_ref()) else {
        return Err(format!("{}: both gift sizes (gift_lesser and gift_full) are required", w.name));
    };
    let expected = match w.id {
        def::LIGHTHOUSE => GiftKind::QuietNights,
        def::STATION => GiftKind::Junction,
        def::LIBRARY => GiftKind::Shelf,
        def::AQUEDUCT => GiftKind::Irrigation,
        _ => return Err(format!("{}: unassigned Work id {}", w.name, w.id)),
    };
    if usize::from(w.id) > crate::works_wire::WORKS_PER_PLACE {
        return Err(format!("{}: no WorkView slot for {}", w.name, w.id));
    }
    // W15: the refusal's line names the Library, so no other Work may ask for a Keep.
    if w.site.needs_always_on != (w.id == def::LIBRARY) {
        return Err(format!("{}: only the Library needs a world that stays on", w.name));
    }
    for gift in [lesser, full] {
        // The numbers of a gift, in field order: exactly its kind's own are set.
        let set = [gift.extra_chunks > 0, gift.beam_blocks > 0, gift.extra_arches > 0, gift.reach_chunks > 0, gift.drawings > 0];
        let own = match expected {
            GiftKind::QuietNights => [true, true, false, false, false],
            GiftKind::Junction => [false, false, true, false, false],
            GiftKind::Irrigation => [false, false, false, true, false],
            GiftKind::Shelf => [false, false, false, false, true],
        };
        let valid = gift.kind == expected && set == own;
        if !valid {
            return Err(format!("{}: wrong gift or parameters for {expected:?}", w.name));
        }
    }
    if expected == GiftKind::Irrigation && (lesser.reach_chunks, full.reach_chunks) != (12, 16) {
        return Err(format!("{}: irrigation must reach 12 then 16 chunks", w.name));
    }
    if expected == GiftKind::Shelf && (lesser.drawings, full.drawings) != (16, 64) {
        return Err(format!("{}: the shelf must hold 16 then 64 drawings", w.name));
    }
    Ok(())
}

/// The rules of one definition, against its stage Plans (`plans` looks one up by name).
fn check_def(w: &WorkDef, plans: &dyn Fn(&str) -> Option<PlanData>) -> Result<(), String> {
    let mut problems = Vec::new();
    let reg = crate::block::BlockRegistry::new();
    if let Err(problem) = check_gifts(w) {
        problems.push(problem);
    }
    let mut staged: Vec<(WorkCell, PlanData, String)> = Vec::new();
    let mut marked: Vec<WorkCell> = Vec::new();
    let mut keystone_steps = 0usize;
    for stage in &w.stages {
        let plan = match &stage.plan {
            Some(p) => match plans(p) {
                Some(plan) => Some(plan),
                None => {
                    problems.push(format!("{}: stage '{}' names Plan '{p}', which is not bundled", w.name, stage.name));
                    None
                }
            },
            None => None,
        };
        if let Some(plan) = &plan {
            if plan.width > MAX_STAGE_SIDE || plan.depth > MAX_STAGE_SIDE || plan.height > MAX_STAGE_SIDE {
                problems.push(format!(
                    "{}: stage '{}' is {} x {} x {}, over the Plan limit of {MAX_STAGE_SIDE}",
                    w.name, stage.name, plan.width, plan.depth, plan.height
                ));
            }
            for c in &plan.cells {
                if !reg.is_known(c.block_id) || c.block_id == crate::block::AIR {
                    problems.push(format!("{}: stage '{}' places unknown block {}", w.name, stage.name, c.block_id));
                } else if crate::works::never_an_item(c.block_id) {
                    problems.push(format!("{}: stage '{}' places block {}, which is never an item", w.name, stage.name, c.block_id));
                }
            }
            staged.push((stage.offset, plan.clone(), stage.name.clone()));
        }
        let has_build = stage.steps.iter().any(|s| matches!(s, StepDef::Build));
        if has_build != plan.is_some() {
            problems.push(format!("{}: stage '{}' has a Build step exactly when it has a Plan", w.name, stage.name));
        }
        for step in &stage.steps {
            match step {
                StepDef::Raise { hands } if *hands == 0 || *hands > MAX_HANDS => {
                    problems.push(format!("{}: stage '{}' asks {hands} hands; 1 to {MAX_HANDS}", w.name, stage.name));
                }
                StepDef::Keystones { count, sockets } => {
                    // S9-5 — a socket's index is its place in the Work's ONE Keystones step (the socket table).
                    keystone_steps += 1;
                    if keystone_steps > 1 {
                        problems.push(format!("{}: stage '{}' holds a second Keystones step; a Work has one", w.name, stage.name));
                    }
                    if sockets.len() > MAX_SOCKETS {
                        problems.push(format!("{}: stage '{}' marks {} sockets; at most {MAX_SOCKETS}", w.name, stage.name, sockets.len()));
                    }
                    if *count == 0 || usize::from(*count) > sockets.len() {
                        problems.push(format!("{}: stage '{}' asks {count} Keystones of {} sockets", w.name, stage.name, sockets.len()));
                    }
                    for s in sockets {
                        // S9-1 recheck — a socket is one physical cell for the whole Work (offsets are from the
                        // stone): marked once across every step of every stage.
                        if marked.contains(s) {
                            problems.push(format!("{}: socket {s:?} is marked more than once (stage '{}')", w.name, stage.name));
                        }
                        marked.push(*s);
                        match plan.as_ref().and_then(|p| in_stage(*s, stage.offset, p).map(|c| (p, c))) {
                            None => problems.push(format!("{}: socket {s:?} is outside stage '{}'s volume", w.name, stage.name)),
                            Some((p, c)) => {
                                if let Some(b) = filled(p, c) {
                                    problems.push(format!("{}: socket {s:?} is block {b} in stage '{}'s Plan, not AIR", w.name, stage.name));
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // The lamp and the plaque are set by the raising: AIR in every stage Plan that covers them.
    for (what, cell) in [("lamp", w.lamp), ("plaque", w.plaque)] {
        for (offset, plan, name) in &staged {
            if let Some(b) = in_stage(cell, *offset, plan).and_then(|c| filled(plan, c)) {
                problems.push(format!("{}: the {what} cell {cell:?} is block {b} in stage '{name}'s Plan, not AIR", w.name));
            }
        }
    }
    // S9-7 carry-in — the lamp and the plaque stand on what their blocks need (`BlockRegistry::attachment`, meta 0 as
    // the raising writes them) in the finished stages: a solid block of a stage Plan, or the stone itself. A support
    // pass drops an attached block with nothing under it, so a lamp in mid-air would fall as an item.
    let solid = |c: [i32; 3]| -> bool {
        if c == [0, 0, 0] {
            return reg.is_solid(crate::block::WORK_STONE);
        }
        let (Ok(x), Ok(y), Ok(z)) = (i16::try_from(c[0]), i16::try_from(c[1]), i16::try_from(c[2])) else { return false };
        let wc: WorkCell = [x, y, z];
        staged.iter().any(|(offset, plan, _)| in_stage(wc, *offset, plan).and_then(|p| filled(plan, p)).is_some_and(|b| reg.is_solid(b)))
    };
    for (what, cell, id) in [("lamp", w.lamp, crate::works::raise::LAMP_BLOCK), ("plaque", w.plaque, crate::block::WORK_PLAQUE)] {
        let at = |d: (i32, i32, i32)| [i32::from(cell[0]) + d.0, i32::from(cell[1]) + d.1, i32::from(cell[2]) + d.2];
        const SIDES: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
        let held = match reg.attachment(id, 0) {
            None => true,
            Some(crate::block::Attachment::Below) => solid(at((0, -1, 0))),
            Some(crate::block::Attachment::Above) => solid(at((0, 1, 0))),
            Some(crate::block::Attachment::Toward(d)) => solid(at(d)),
            Some(crate::block::Attachment::AnySide) => SIDES.iter().any(|&d| solid(at(d))),
        };
        if !held {
            problems.push(format!("{}: the {what} cell {cell:?} has no support in the finished stage Plans (its block would drop)", w.name));
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// The player text of a definition: no money word, no "safe" (T §12).
fn check_words(w: &WorkDef) -> Result<(), String> {
    let mut texts = vec![w.name.clone()];
    texts.extend(w.stages.iter().map(|s| s.name.clone()));
    let mut problems = Vec::new();
    for t in &texts {
        for word in banned_in(t, BANNED_MONEY_WORDS).into_iter().chain(banned_in(t, PLACE_COPY_BANNED)) {
            problems.push(format!("{}: '{t}' uses the banned word '{word}'", w.name));
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// No source under `works/` names a persona read outside a comment.
fn check_no_persona_reads(files: &[(String, String)]) -> Result<(), String> {
    let mut problems = Vec::new();
    for (name, text) in files {
        for (n, line) in text.lines().enumerate() {
            let code = line.trim_start();
            if code.starts_with("//") {
                continue;
            }
            let code = code.split("//").next().unwrap_or(code);
            for bad in PERSONA_READS {
                if code.contains(bad) {
                    problems.push(format!("works/{name}:{}: names {bad}; a Work never reads a persona (use Stamp::at)", n + 1));
                }
            }
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

fn works_sources() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/works");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).expect("src/works lists").flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.ends_with(".rs") {
            out.push((name, std::fs::read_to_string(e.path()).expect("reads")));
        }
    }
    out.sort();
    out
}

// ── The bundled corpus passes ─────────────────────────────────────────────

#[test]
fn the_lighthouse_definition_passes_the_lint() {
    assert!(!def::WORK_SOURCES.is_empty());
    for (name, json) in def::WORK_SOURCES {
        check_no_unknown_fields(name, json).unwrap_or_else(|e| panic!("{e}"));
        let w: WorkDef = serde_json::from_str(json).unwrap();
        check_def(&w, &bundled_plans).unwrap_or_else(|e| panic!("{e}"));
        check_words(&w).unwrap_or_else(|e| panic!("{e}"));
    }
    assert_eq!(def::bundled().len(), def::WORK_SOURCES.len(), "every bundled definition parses at run time");
    let mut ids: Vec<u8> = def::bundled().iter().map(|w| w.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), def::bundled().len(), "Work ids are unique");
    check_no_persona_reads(&works_sources()).unwrap_or_else(|e| panic!("{e}"));
    // The Lighthouse's numbers (Spec W §3.2): three Plan stages within the limit, four sockets, four hands.
    let w = lighthouse();
    assert_eq!((w.footprint, w.height), ([13, 13], 40));
    // The 3 x 3 x 3 hall round the stone stays AIR in the footing.
    let footing = bundled_plans("lighthouse_footing").unwrap();
    for dx in -1i16..=1 {
        for dy in 0i16..=2 {
            for dz in -1i16..=1 {
                let c = in_stage([dx, dy, dz], w.stages[0].offset, &footing).unwrap();
                assert_eq!(filled(&footing, c), None, "the hall at {dx},{dy},{dz}");
            }
        }
    }
}

// ── Each check bites ──────────────────────────────────────────────────────

#[test]
fn works_lint_fails_a_gift_on_the_wrong_work_or_with_the_wrong_reach() {
    let mut w = def::work(def::AQUEDUCT).expect("the Aqueduct is bundled").clone();
    w.gift_full.as_mut().unwrap().reach_chunks = 12;
    assert!(check_gifts(&w).unwrap_err().contains("12 then 16"));
    w.gift_full = lighthouse().gift_full;
    assert!(check_gifts(&w).unwrap_err().contains("Irrigation"));
    w.id = 5;
    assert!(check_gifts(&w).unwrap_err().contains("unassigned"));
    let library = def::work(def::LIBRARY).expect("the Library is bundled");
    let mut w = library.clone();
    w.gift_full.as_mut().unwrap().drawings = 16;
    assert!(check_gifts(&w).unwrap_err().contains("16 then 64"));
    let mut w = library.clone();
    w.gift_lesser.as_mut().unwrap().reach_chunks = 12;
    assert!(check_gifts(&w).unwrap_err().contains("Shelf"));
    let mut w = library.clone();
    w.site.needs_always_on = false;
    assert!(check_gifts(&w).unwrap_err().contains("only the Library"));
    let mut lighthouse = lighthouse();
    lighthouse.gift_lesser.as_mut().unwrap().reach_chunks = 16;
    assert!(check_gifts(&lighthouse).unwrap_err().contains("QuietNights"));
}

#[test]
fn works_lint_fails_an_unknown_field() {
    let json = lighthouse_json().replacen("\"height\": 40,", "\"height\": 40, \"heigth\": 3,", 1);
    assert!(json.contains("heigth"), "the fixture edit took");
    assert!(check_no_unknown_fields("typo", &json).unwrap_err().contains("heigth"));
    let json = lighthouse_json().replacen("\"kind\": \"Build\"", "\"kind\": \"Build\", \"speed\": 2", 1);
    assert!(check_no_unknown_fields("typo", &json).unwrap_err().contains("speed"), "inside a step");
    let json = lighthouse_json().replacen("\"kind\": \"Build\"", "\"kind\": \"Bild\"", 1);
    assert!(check_no_unknown_fields("kind", &json).is_err(), "an unknown step kind");
}

#[test]
fn works_lint_fails_a_money_word() {
    let mut w = lighthouse();
    w.stages[2].name = "Earn the garden".into();
    assert!(check_words(&w).unwrap_err().contains("earn"));
    let mut w = lighthouse();
    w.name = "The Bitcoin Lighthouse".into();
    assert!(check_words(&w).is_err());
}

#[test]
fn works_lint_fails_the_word_safe() {
    let mut w = lighthouse();
    w.stages[0].name = "A safe footing".into();
    assert!(check_words(&w).unwrap_err().contains("safe"));
}

#[test]
fn works_lint_fails_hands_above_eight() {
    let mut w = lighthouse();
    for s in &mut w.stages {
        for step in &mut s.steps {
            if let StepDef::Raise { hands } = step {
                *hands = MAX_HANDS + 1;
            }
        }
    }
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("hands"));
}

#[test]
fn works_lint_fails_sockets_above_eight() {
    let mut w = lighthouse();
    for step in &mut w.stages[1].steps {
        if let StepDef::Keystones { sockets, .. } = step {
            let first = sockets[0];
            sockets.resize(MAX_SOCKETS + 1, first);
        }
    }
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("at most"));
}

/// S9-1 fix round (Codex minor) — four Keystones asked at one repeated AIR cell would leave four placements at one
/// physical socket: the lint asks for distinct sockets.
#[test]
fn works_lint_fails_duplicate_socket() {
    let mut w = lighthouse();
    for step in &mut w.stages[1].steps {
        if let StepDef::Keystones { sockets, .. } = step {
            let first = sockets[0];
            sockets[1] = first;
        }
    }
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("more than once"));
}

/// S9-1 recheck (Codex, Minor) — a socket is one physical cell for the whole Work (offsets are from the stone):
/// a second Keystones step, in the same stage or another, may not mark a cell an earlier step marked.
#[test]
fn works_lint_fails_a_socket_marked_by_two_steps() {
    for other_stage in [1usize, 2] {
        let mut w = lighthouse();
        let first = w.stages[1]
            .steps
            .iter()
            .find_map(|s| match s {
                StepDef::Keystones { sockets, .. } => Some(sockets[0]),
                _ => None,
            })
            .expect("the tower has a Keystones step");
        w.stages[other_stage].steps.push(StepDef::Keystones { count: 1, sockets: vec![first] });
        assert!(
            check_def(&w, &bundled_plans).unwrap_err().contains("more than once"),
            "stage {other_stage}: a socket two steps mark"
        );
    }
}

#[test]
fn works_lint_fails_a_missing_gift_size() {
    let mut w = lighthouse();
    w.gift_full = None;
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("gift"));
    let json = lighthouse_json().replacen("\"gift_lesser\"", "\"gift_lesser_x\"", 1);
    let w: WorkDef = serde_json::from_str(&json).unwrap();
    assert!(check_def(&w, &bundled_plans).is_err(), "a misspelt gift reads as missing");
}

#[test]
fn works_lint_fails_a_stage_over_32() {
    let mut w = lighthouse();
    let big = |name: &str| {
        let mut p = bundled_plans(name)?;
        if name == "lighthouse_tower" {
            p.height = MAX_STAGE_SIDE + 1;
        }
        Some(p)
    };
    assert!(check_def(&w, &big).unwrap_err().contains("over the Plan limit"));
    w.stages[1].plan = Some("no_such_plan".into());
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("not bundled"));
}

#[test]
fn works_lint_fails_a_socket_outside_its_stage() {
    let mut w = lighthouse();
    for step in &mut w.stages[1].steps {
        if let StepDef::Keystones { sockets, .. } = step {
            sockets[0] = [0, 2, -4]; // the footing's layer, below the tower
        }
    }
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("outside"));
}

#[test]
fn works_lint_fails_a_socket_that_is_not_air() {
    let mut w = lighthouse();
    for step in &mut w.stages[1].steps {
        if let StepDef::Keystones { sockets, .. } = step {
            sockets[0] = [0, 10, -4]; // in the tower's wall, a layer that is cobblestone
        }
    }
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("not AIR"));
    let mut w = lighthouse();
    w.lamp = [0, 32, 0]; // the lamp room's floor
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("lamp"));
}

#[test]
fn works_lint_fails_stamp_now_in_works() {
    let files = vec![("site.rs".to_string(), "fn f() { let s = Stamp::now(&b); }\n".to_string())];
    assert!(check_no_persona_reads(&files).unwrap_err().contains("Stamp::now"));
    let files = vec![("x.rs".to_string(), "let k = crate::profile::current_owner_pubkey();\n".to_string())];
    assert!(check_no_persona_reads(&files).is_err());
    let files = vec![("x.rs".to_string(), "/// never `Stamp::now` here\n// current_owner_pubkey\n".to_string())];
    assert!(check_no_persona_reads(&files).is_ok(), "a comment names it freely");
}

/// S9-5 — a socket's index is its place in the Work's one Keystones step: a second Keystones step is refused.
#[test]
fn works_lint_fails_a_second_keystones_step() {
    let mut w = lighthouse();
    w.stages[3].steps.insert(0, StepDef::Keystones { count: 1, sockets: vec![[0, 33, 3]] });
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("a second Keystones step"));
}

/// S9-7 carry-in (Codex blocker) — a lamp with nothing under it in the finished stages would drop at the next support
/// pass: the lint asks for the support its block needs.
#[test]
fn works_lint_fails_a_lamp_with_no_support() {
    let mut w = lighthouse();
    w.lamp = [0, 35, 0]; // above the plinth's lamp cell: AIR under it
    assert!(check_def(&w, &bundled_plans).unwrap_err().contains("no support"));
    // The plinth gone from the lamp room: the bundled lamp cell itself has nothing under it.
    let no_plinth = |name: &str| {
        let mut p = bundled_plans(name)?;
        if name == "lighthouse_lamp" {
            p.cells.retain(|c| (c.rx, c.ry, c.rz) != (6, 1, 6));
        }
        Some(p)
    };
    assert!(check_def(&lighthouse(), &no_plinth).unwrap_err().contains("no support"));
    // A plaque has no attachment: it stands anywhere AIR.
    assert!(check_def(&lighthouse(), &bundled_plans).is_ok());
}
