//! Tier 3 S11 H4 (decision 12) — the refused-marks file: two words or hex, bounded, the last good list kept.

use super::*;

fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("axenstax-refused-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn key(a: u8, b: u8, fill: u8) -> MarkKey {
    let mut k = [fill; 32];
    k[0] = a;
    k[1] = b;
    MarkKey(k)
}

/// Decision 12 — two words refuse every mark that shows those words (whatever the rest of its key), in any case
/// and spacing; hex refuses that one mark only; a pair no mark can show, or any other line, refuses nothing.
#[test]
fn a_two_word_refusal_refuses_every_mark_with_those_words() {
    let a = key(0x13, 0x27, 0xAA);
    let a_twin = key(0x13, 0x27, 0x55); // other makers' marks with the same two words
    let a_cousin = key(0xF3, 0xD7, 0x01); // the words come from the low four bits of each byte
    let b = key(0x14, 0x27, 0xAA);
    assert_eq!(two(&a), two(&a_twin));
    assert_eq!(two(&a), two(&a_cousin));
    assert_ne!(two(&a), two(&b));

    let words = Refused::parse(&format!("  {}  \n", two(&a).to_uppercase().replace(' ', "   ")));
    assert_eq!(words.lines().len(), 1);
    for k in [&a, &a_twin, &a_cousin] {
        assert!(words.refuses_key(k), "two words refuse every mark that shows them");
    }
    assert!(!words.refuses_key(&b), "and no other");

    let one = Refused::parse(&hex::encode(a.0));
    assert!(one.refuses_key(&a), "hex refuses that mark");
    assert!(!one.refuses_key(&a_twin), "and only that one");
    assert_eq!(one.lines()[0].shown(), two(&a), "a hex line is shown as two words, never hex");

    let junk = Refused::parse("# a note\n\nnot a mark at all\nzz\nhello there\n0123\n");
    assert!(junk.lines().is_empty(), "comments, blanks and junk refuse nothing: {junk:?}");
    assert!(parse_line("Amber Heron Moss").is_none(), "three words are not a mark's");

    // A Plan carrying the mark, or naming it among its ancestors, is refused; one with no mark never is.
    assert!(words.refuses(Some(&a), []), "its own mark");
    assert!(words.refuses(Some(&b), [&a_twin]), "an ancestor's");
    assert!(!words.refuses(None, []), "an unmarked Plan escapes (T6)");
}

fn two(k: &MarkKey) -> String {
    crate::plan_mark::two_words(k)
}

/// Decision 12 — the read is bounded: a file past 64 KiB is never parsed, and it (or one that becomes
/// unreadable) keeps the last good list rather than clearing it; a missing file is an empty list; a good file
/// read again replaces it. Adding a line keeps the host's own lines and comments, and is never written over a
/// file past its bound.
#[test]
fn an_oversized_refusal_file_keeps_the_last_good_list() {
    let dir = temp("oversized");
    let path = path(&dir);
    let a = key(1, 2, 3);
    let mut kept = Kept::default();
    assert!(kept.now(&path).lines().is_empty(), "missing: empty");

    std::fs::write(&path, format!("# mine\n{}\n", hex::encode(a.0))).unwrap();
    assert!(kept.now(&path).refuses_key(&a), "read");

    // Past the bound by one byte: a valid list that would refuse nothing if it were parsed.
    let mut big = "# padding\n".repeat((MAX_BYTES as usize / 10) + 1);
    big.truncate(MAX_BYTES as usize + 1);
    assert_eq!(big.len() as u64, MAX_BYTES + 1);
    std::fs::write(&path, &big).unwrap();
    assert_eq!(read(&path), Err(Problem::TooLarge));
    assert!(kept.now(&path).refuses_key(&a), "oversized: the last good list stands");
    assert!(kept.last().refuses_key(&a));
    let b = key(9, 9, 9);
    assert_eq!(add(&mut kept, &path, Refusal::Key(b)), Err("The refused marks file couldn't be written, so nothing changed."));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), big, "not written over");

    // Not text: unreadable, the last good list stands.
    std::fs::write(&path, [0xFFu8, 0xFE, 0x00, 0x80]).unwrap();
    assert_eq!(read(&path), Err(Problem::Unreadable));
    assert!(kept.now(&path).refuses_key(&a), "unreadable: the last good list stands");

    // Exactly at the bound is read.
    let mut edge = format!("{}\n", hex::encode(b.0));
    edge.push_str(&"#".repeat(MAX_BYTES as usize - edge.len()));
    std::fs::write(&path, &edge).unwrap();
    let now = kept.now(&path);
    assert!(now.refuses_key(&b) && !now.refuses_key(&a), "a good file replaces the list");

    // Adding keeps what the host wrote.
    std::fs::write(&path, "# my list\nnot a mark\n").unwrap();
    assert_eq!(add(&mut kept, &path, Refusal::Key(a)), Ok(ADDED));
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("# my list\nnot a mark\n") && text.ends_with(&format!("{}\n", hex::encode(a.0))), "{text}");
    assert!(kept.last().refuses_key(&a), "the kept list is the new one");
    assert_eq!(add(&mut kept, &path, Refusal::Key(a)), Ok(ADDED));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text, "a line already there is not added twice");

    // Another world's file starts from its own list, not this one's.
    let other = temp("oversized-other");
    assert!(kept.now(&super::path(&other)).lines().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}

/// Review m1 — at the first read in a world, a file past its bound or not text refuses nothing (there is no
/// last good list) and the hosting panel is told so ([`UNREAD`]); once a good list is in force a bad file keeps
/// it and the panel says nothing; a missing file, or the file fixed, says nothing; another world starts again.
#[test]
fn a_refused_marks_file_unreadable_at_the_first_read_refuses_nothing_and_says_so() {
    let dir = temp("unread-first");
    let path = path(&dir);
    let a = key(4, 5, 6);
    let mut big = format!("{}\n", hex::encode(a.0));
    big.push_str(&"#".repeat(MAX_BYTES as usize + 1 - big.len()));
    for (shape, bytes) in [("oversized", big.clone().into_bytes()), ("not text", vec![0xFFu8, 0xFE, 0x00, 0x80])] {
        let mut kept = Kept::default();
        std::fs::write(&path, &bytes).unwrap();
        assert!(kept.now(&path).lines().is_empty(), "{shape}: no last good list, nothing refused");
        assert_eq!(kept.notice(), Some(UNREAD), "{shape}: the panel says so");
        std::fs::write(&path, format!("{}\n", hex::encode(a.0))).unwrap();
        assert!(kept.now(&path).refuses_key(&a), "{shape}: fixed, read");
        assert_eq!(kept.notice(), None, "{shape}: fixed, nothing said");
        std::fs::write(&path, &bytes).unwrap();
        assert!(kept.now(&path).refuses_key(&a), "{shape}: later, the last good list stands");
        assert_eq!(kept.notice(), None, "{shape}: and no marks-refused-none line, which would be false");
        let other = temp("unread-other");
        let other_path = super::path(&other);
        std::fs::write(&other_path, &bytes).unwrap();
        assert!(kept.now(&other_path).lines().is_empty());
        assert_eq!(kept.notice(), Some(UNREAD), "{shape}: another world starts again");
        let _ = std::fs::remove_dir_all(&other);
    }
    let mut kept = Kept::default();
    std::fs::remove_file(&path).unwrap();
    assert!(kept.now(&path).lines().is_empty());
    assert_eq!(kept.notice(), None, "missing: an empty list, nothing said");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Review m3 — "Refuse this mark" while the world is frozen for a handover writes nothing into its folder (the
/// save fence the other world files obey): the file stays as it was, the host is told it couldn't be written,
/// and no temporary file is left. With the fence lifted the same add lands, keeping the file's own mode.
#[test]
fn adding_a_refused_mark_obeys_the_handover_fence_and_keeps_the_files_mode() {
    let dir = temp("fenced");
    let path = path(&dir);
    let a = key(7, 8, 9);
    std::fs::write(&path, "# mine\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    }
    let mut kept = Kept::default();
    crate::save_fence::raise(&dir);
    let fenced = add(&mut kept, &path, Refusal::Key(a));
    crate::save_fence::forget(&dir);
    assert_eq!(fenced, Err("The refused marks file couldn't be written, so nothing changed."));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# mine\n", "nothing written into a frozen world");
    let names: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(names, vec![std::ffi::OsString::from(FILE_NAME)], "no temporary file left");
    assert!(!kept.now(&path).refuses_key(&a));

    assert_eq!(add(&mut kept, &path, Refusal::Key(a)), Ok(ADDED), "the fence lifted, it lands");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("# mine\n{}\n", hex::encode(a.0)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640, "the file's own mode kept");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The words the host is shown carry no money word.
#[test]
fn the_refused_marks_words_carry_no_money_word() {
    use crate::copy_lint::{banned_in, BANNED_MONEY_WORDS};
    use crate::plans_from_outside as p;
    let shown = p::PlansFromOutside::ALL.map(p::PlansFromOutside::shown);
    for line in [REFUSE_THIS_MARK, REFUSED_HERE, ADDED, NOT_A_MARK, LABEL, UNREAD, BROAD_NOTE, LIMIT_NOTE, p::LABEL, p::HINT, p::NOT_FROM_YOU]
        .into_iter()
        .chain(shown)
    {
        assert!(banned_in(line, BANNED_MONEY_WORDS).is_empty(), "{line}");
    }
}
