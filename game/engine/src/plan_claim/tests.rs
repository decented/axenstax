use super::*;
use crate::plan_tables::MakerRow;

fn npub(tag: u8) -> AuthorKey {
    AuthorKey::Npub(format!("npub1test{tag}"))
}

fn tables_with(design: DesignHash, drew: Option<Drew>, holds: &[(MarkKey, AuthorKey)]) -> PlanTables {
    let mut t = PlanTables::default();
    t.makers.insert(design, MakerRow { drew, holds: holds.iter().cloned().collect() });
    t
}

/// Decision 2 — the three lines, in their words, for the mark the item carries only; the mark as two words.
#[test]
fn the_maker_lines_name_the_drawer_and_the_holder_of_this_mark() {
    let (design, mine, theirs) = ([5; 32], MarkKey([1; 32]), MarkKey([2; 32]));
    let t = tables_with(design, Some(Drew::Key(npub(1))), &[(mine, npub(2))]);
    let roster = |k: &AuthorKey| match k {
        AuthorKey::Npub(n) if n == "npub1test1" => Some("Robin".to_string()),
        AuthorKey::Npub(n) if n == "npub1test2" => Some("ash".to_string()),
        _ => None,
    };
    assert_eq!(
        maker_lines(&t, Some(&design), Some(mine), &roster),
        vec![
            format!("Made by the hand of {}", crate::plan_mark::two_words(&mine)),
            "Drawn here by Robin".to_string(),
            "Ash holds this mark".to_string(),
        ]
    );
    // Another mark of the same design: drawn by the same person, held by nobody.
    assert_eq!(maker_lines(&t, Some(&design), Some(theirs), &roster)[1..], ["Drawn here by Robin".to_string()]);
    // An unmarked item of the design: drew only. A design the world has no row for: nothing but the mark.
    assert_eq!(maker_lines(&t, Some(&design), None, &roster), vec!["Drawn here by Robin".to_string()]);
    assert_eq!(maker_lines(&t, Some(&[6; 32]), Some(mine), &roster).len(), 1);
    assert!(maker_lines(&t, None, None, &roster).is_empty());
}

/// B §3.2, §3.7 — a mark is never shown as hex, and a signed-out first capture shows no line naming anyone
/// (never the word "anonymous").
#[test]
fn a_mark_shows_as_two_words_never_hex_and_a_signed_out_drawer_is_not_named() {
    let (design, mark) = ([5; 32], MarkKey([0xAB; 32]));
    let t = tables_with(design, Some(Drew::Anonymous), &[]);
    let lines = maker_lines(&t, Some(&design), Some(mark), &|_| None);
    assert_eq!(lines, vec![format!("Made by the hand of {}", crate::plan_mark::two_words(&mark))]);
    let all = lines.join("\n").to_lowercase();
    assert!(!all.contains(&hex::encode(mark.0)) && !all.contains(&hex::encode(&mark.0[..4])), "no hex of the mark");
    assert!(!all.contains("anonymous"));
    assert_eq!(crate::plan_mark::two_words(&mark).split(' ').count(), 2);
}

/// Decision 2 — the name a line shows after the maker leaves (a joiner gone from the roster) or the seat changes
/// hands (another persona signed in at seat 0): never a name the key does not have now, and a seat key is
/// always the seat, never whoever sits there now.
#[test]
fn the_maker_line_after_the_maker_leaves_or_the_seat_changes_hands() {
    let (design, mark) = ([5; 32], MarkKey([1; 32]));
    let joiner = npub(1);
    let persona = npub(2);
    let t = tables_with(design, Some(Drew::Key(joiner.clone())), &[(mark, persona.clone())]);
    let lines_with = |present: bool, seat_0: Option<(&str, Option<String>)>| {
        let roster = |k: &AuthorKey| {
            let joined = |k: &AuthorKey| (present && *k == joiner).then(|| "Robin".to_string());
            present_name(k, &joined, seat_0.clone())
        };
        maker_lines(&t, Some(&design), Some(mark), &roster)[1..].to_vec()
    };
    // The joiner in the world, the persona signed in at seat 0.
    assert_eq!(
        lines_with(true, Some(("npub1test2", Some("Ash".into())))),
        vec!["Drawn here by Robin".to_string(), "Ash holds this mark".to_string()]
    );
    // The joiner left; another persona sits at seat 0 under seat 0's roster name.
    assert_eq!(
        lines_with(false, Some(("npub1test3", Some("Bea".into())))),
        vec!["Drawn here by someone who played here".to_string(), "Someone who played here holds this mark".to_string()]
    );
    // A seat key: the seat, whoever is at it now.
    let seat = tables_with(design, Some(Drew::Key(AuthorKey::Local(0))), &[(mark, AuthorKey::Local(1))]);
    let bea = |k: &AuthorKey| present_name(k, &|_| Some("Bea".into()), Some(("npub1test3", Some("Bea".into()))));
    assert_eq!(
        maker_lines(&seat, Some(&design), Some(mark), &bea)[1..],
        ["Drawn here by player 1 on this computer".to_string(), "Player 2 on this computer holds this mark".to_string()]
    );
    // A roster name is shown sanitised; an empty one is no name.
    let odd = |_: &AuthorKey| Some(" \u{200B} ".to_string());
    assert_eq!(shown_name(&joiner, &odd), SOMEONE_WHO_PLAYED_HERE);
}

/// Decision 10 — naming your copy changes the name only (cut to the capture dialog's limit); the mark key and
/// the design hash stay. An empty name, the same name and a joined client's stand-in change nothing.
#[test]
fn naming_a_copy_changes_its_name_and_nothing_else() {
    let mut p = PlanData::debug_3x3_stone();
    p.set_mark(MarkKey([3; 32]));
    let (mark, design) = (p.mark, crate::plan_wash::design_hash(&p));
    assert!(name_copy(&mut p, "  The Long Barn  "));
    assert_eq!(p.name, "The Long Barn");
    assert_eq!((p.mark, crate::plan_wash::design_hash(&p)), (mark, design));
    assert!(name_copy(&mut p, &"x".repeat(100)));
    assert_eq!(p.name.chars().count(), PLAN_NAME_CHARS);
    assert!(!name_copy(&mut p, "   "));
    let same = p.name.clone();
    assert!(!name_copy(&mut p, &same));
    let mut stub = PlanData::marker_placeholder([4; 32], true);
    assert!(!name_copy(&mut stub, "Mine"));
    assert_eq!(stub.name, "Plan");
}

/// T9 — `fits_claim` counts the row a claim adds, or the one entry it adds to a row there already.
#[test]
fn fits_claim_counts_what_a_claim_adds() {
    let mut t = PlanTables::default();
    assert!(t.fits_claim(&[1; 32], MarkKey([1; 32]), &npub(1)));
    t.makers.insert([1; 32], MakerRow::default());
    let base = t.encoded_bytes();
    let mut after = t.clone();
    after.makers.get_mut(&[1; 32]).unwrap().holds.insert(MarkKey([1; 32]), npub(1));
    let added = after.encoded_bytes() - base;
    assert!(added > 32, "a key and a holder");
    // Count fixed-width marks from the measured base. Keep the same keys on either
    // side of the point where the claim stops fitting, without rescanning each prefix.
    let row = |k| crate::plan_tables::MarkRow { design_hash: k, sig: [0; 64], ancestors: Vec::new() };
    let per = bincode::serialized_size(&(MarkKey([0; 32]), row([0; 32]))).unwrap();
    let pad_to = |t: &mut PlanTables, target: u64| {
        let count = (target - base).div_ceil(per);
        let start = u32::try_from(t.marks.len()).unwrap();
        for i in start..u32::try_from(count).unwrap() {
            let mut k = [0u8; 32];
            k[..4].copy_from_slice(&i.to_le_bytes());
            t.marks.insert(MarkKey(k), row(k));
        }
        let size = t.encoded_bytes();
        assert_eq!(size, base + count * per);
        assert!(size >= target && size - per < target);
    };
    pad_to(&mut t, MAX_TABLE_BYTES_FOR_TEST - 200);
    assert!(t.fits_claim(&[1; 32], MarkKey([1; 32]), &npub(1)));
    pad_to(&mut t, MAX_TABLE_BYTES_FOR_TEST - added + 1);
    assert!(!t.fits_claim(&[1; 32], MarkKey([1; 32]), &npub(1)));
}

const MAX_TABLE_BYTES_FOR_TEST: u64 = crate::plan_tables::MAX_TABLE_BYTES;

/// No money or earning word on any line this module shows.
#[test]
fn the_claim_words_carry_no_money_word() {
    use crate::copy_lint::{banned_in, BANNED_MONEY_WORDS};
    let refusals = [
        ClaimRefusal::NotKeptHere,
        ClaimRefusal::NotYours,
        ClaimRefusal::Stale,
        ClaimRefusal::Failed,
        ClaimRefusal::Full,
        ClaimRefusal::NoNonce,
    ];
    let mut all: Vec<String> = refusals.iter().map(|r| r.words().to_string()).collect();
    all.extend([SOMEONE_WHO_PLAYED_HERE, DRAWN_HERE_BY_YOU, YOU_HOLD_THIS_MARK, SHOW_THIS_IS_MINE, NAME_YOUR_COPY, SHOWN_AS_YOURS].map(str::to_string));
    all.push(seat_words(0));
    all.push(mark_line(&MarkKey([0; 32])));
    for line in all {
        assert!(banned_in(&line, BANNED_MONEY_WORDS).is_empty(), "{line}");
        assert!(!line.to_lowercase().contains("anonymous"), "{line}");
    }
}

/// Ruling R-H2-1 — the persona who drew a design is told "Drawn here by you", never the roster fallback or a
/// roster name; anyone else sees the drawer as before, and a viewer who is not the drawer is not told "you".
#[test]
fn the_maker_is_told_drawn_here_by_you() {
    let (design, mark) = ([5; 32], MarkKey([6; 32]));
    let me = npub(1);
    let t = tables_with(design, Some(Drew::Key(me.clone())), &[]);
    let nobody = |_: &AuthorKey| None;
    let robin = |_: &AuthorKey| Some("Robin".to_string());
    assert_eq!(maker_lines_for(&t, Some(&design), Some(mark), &nobody, Some(&me))[1..], [DRAWN_HERE_BY_YOU.to_string()]);
    assert_eq!(maker_lines_for(&t, Some(&design), Some(mark), &robin, Some(&me))[1..], [DRAWN_HERE_BY_YOU.to_string()]);
    assert_eq!(
        maker_lines_for(&t, Some(&design), Some(mark), &nobody, Some(&npub(2)))[1..],
        ["Drawn here by someone who played here".to_string()]
    );
    assert_eq!(maker_lines_for(&t, Some(&design), Some(mark), &robin, None)[1..], ["Drawn here by Robin".to_string()]);
    // A seat key is never "you": a seat proves nobody.
    let seat = tables_with(design, Some(Drew::Key(AuthorKey::Local(0))), &[]);
    assert_eq!(
        maker_lines_for(&seat, Some(&design), None, &nobody, Some(&AuthorKey::Local(0))),
        ["Drawn here by player 1 on this computer".to_string()]
    );
}

/// Ruling R-H3a-3 — the persona who holds a mark (it proved it keeps the mark's secret) is told "You hold this
/// mark" in place of the holder line, whatever the roster says; anyone else sees the holder as before; a seat
/// key is never "you"; and a viewer is told "you" only for the mark it holds, not for another mark of the design.
#[test]
fn the_holder_is_told_you_hold_this_mark() {
    let (design, mark, other) = ([5; 32], MarkKey([6; 32]), MarkKey([7; 32]));
    let me = npub(1);
    let t = tables_with(design, Some(Drew::Key(npub(3))), &[(mark, me.clone())]);
    let nobody = |_: &AuthorKey| None;
    let robin = |_: &AuthorKey| Some("Robin".to_string());
    for roster in [&nobody as &dyn Fn(&AuthorKey) -> Option<String>, &robin] {
        let lines = maker_lines_for(&t, Some(&design), Some(mark), roster, Some(&me));
        assert_eq!(lines.last().map(String::as_str), Some(YOU_HOLD_THIS_MARK), "{lines:?}");
        assert!(lines.iter().all(|l| !l.contains("holds this mark")), "no holder line for the viewer's own: {lines:?}");
    }
    assert_eq!(
        maker_lines_for(&t, Some(&design), Some(mark), &nobody, Some(&npub(2))).last().map(String::as_str),
        Some("Someone who played here holds this mark")
    );
    assert_eq!(maker_lines_for(&t, Some(&design), Some(mark), &robin, None).last().map(String::as_str), Some("Robin holds this mark"));
    assert!(
        !maker_lines_for(&t, Some(&design), Some(other), &nobody, Some(&me)).iter().any(|l| l == YOU_HOLD_THIS_MARK),
        "another mark of the design is not the viewer's"
    );
    let seat = tables_with(design, None, &[(mark, AuthorKey::Local(1))]);
    assert_eq!(
        maker_lines_for(&seat, Some(&design), Some(mark), &nobody, Some(&AuthorKey::Local(1))).last().map(String::as_str),
        Some("Player 2 on this computer holds this mark")
    );
}
