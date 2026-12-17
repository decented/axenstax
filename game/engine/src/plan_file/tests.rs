//! Tier 3 S11 step H3a — the `.axeplan` format's own rules: the link hashes, the capped read, the bounded
//! decoder. The whole route (capture, write, read, admit, record) is in `test_integration::plan_file`.

use super::*;
use crate::plan::{CapturedCell, DerivationLink, PlanKind};

/// A sound version-2 body of `n` stone cells in a row.
pub(crate) fn body(n: u8, name: &str) -> PlanData {
    let mut p = PlanData::from_imported(
        name.to_string(),
        n,
        1,
        1,
        (0..n).map(|x| CapturedCell { rx: x, ry: 0, rz: 0, block_id: crate::block::STONE, meta: 0 }).collect(),
    );
    p.authored_in = "survival".into();
    p
}

/// A reader that fails the test if it is read at all.
struct Untouchable;
impl Read for Untouchable {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        panic!("a file past the bound was read");
    }
}

/// T3 — the rebuilt link hashes, computed independently (Python `hashlib`).
#[test]
fn the_file_link_hashes_have_these_known_answers() {
    assert_eq!(hex::encode(link_hash(&[7; 32])), "defb08cd93a8daa05a6efa7c8cb256671fc6f6e4bc4146e368e21a5efb3b998a");
    assert_eq!(
        hex::encode(unpaired_link_hash(&[7; 32], 3)),
        "4e7aa7079573eaeb3578d2646756b8b5ccc78ccb88dd4804d516ce9963f96b51"
    );
}

/// T3, R-H3a-1 — ancestors stand for the links before the Plan's own, aligned at the end; an earlier link with no
/// carried pair takes the child's design hash and its index; the Plan's own link is `link_hash` of the child's
/// design hash; an empty chain gets the Plan's own.
#[test]
fn rebuilt_links_take_the_carried_ancestor_or_the_child_and_index() {
    let m = |b: u8| Mark { key: crate::plan_mark::MarkKey([b; 32]), sig: [b; 64] };
    let link = || DerivationLink {
        author_npub: "npub1x".into(),
        plan_name: "Secret".into(),
        license: PlanLicense::Ccbysa,
        captured_at: 9,
        plan_hash: [0xEE; 32],
    };
    let mut p = body(2, "x");
    p.derivation_chain = vec![link(), link(), link()];
    let child = crate::plan_wash::design_hash(&p);
    // Two generations carried for two earlier links: in order.
    rebuild_chain(&mut p, &[Some(([1; 32], m(1))), None]);
    let hashes: Vec<_> = p.derivation_chain.iter().map(|l| l.plan_hash).collect();
    assert_eq!(hashes, vec![link_hash(&[1; 32]), unpaired_link_hash(&child, 1), link_hash(&child)]);
    // More carried than the chain names: the newest stand for the links there are.
    rebuild_chain(&mut p, &[Some(([1; 32], m(1))), Some(([2; 32], m(2))), Some(([3; 32], m(3)))]);
    assert_eq!(p.derivation_chain[0].plan_hash, link_hash(&[2; 32]));
    assert_eq!(p.derivation_chain[1].plan_hash, link_hash(&[3; 32]));
    // Fewer: the oldest link has none.
    rebuild_chain(&mut p, &[Some(([4; 32], m(4)))]);
    assert_eq!(p.derivation_chain[0].plan_hash, unpaired_link_hash(&child, 0));
    assert_eq!(p.derivation_chain[1].plan_hash, link_hash(&[4; 32]));
    // An empty chain.
    p.derivation_chain.clear();
    rebuild_chain(&mut p, &[]);
    assert_eq!(p.derivation_chain.len(), 1);
    assert_eq!(p.derivation_chain[0].plan_hash, link_hash(&child));
    // The own link is never the child-and-index form, whatever is carried.
    assert!(p.derivation_chain.iter().all(|l| l.plan_hash != unpaired_link_hash(&child, 0)));
}

/// Ruling R-H3a-2 — admission refuses a Plan of a version newer than this build knows, with the words for a
/// Plan it cannot read, and takes the newest version it knows.
#[test]
fn admission_refuses_a_plan_version_newer_than_it_knows() {
    let at = |v: u8| {
        let mut p = body(2, "");
        p.version = v;
        admit(Incoming { plan: p, mark: None, ancestors: Vec::new() })
    };
    assert!(at(crate::plan::NEWEST_PLAN_VERSION).is_ok(), "the newest version it knows");
    assert!(at(MARKED_PLAN_VERSION).is_ok());
    assert!(at(1).is_ok(), "an old Plan");
    assert_eq!(at(crate::plan::NEWEST_PLAN_VERSION + 1), Err(FileRefusal::Malformed));
    assert_eq!(at(200), Err(FileRefusal::Malformed));
    assert_eq!(FileRefusal::Malformed.words(), "That isn't a Plan file this game can open.");
}

/// Decision 6 — a file of 512 KiB and one byte is refused before a byte of it is read; a length that lied (or
/// a file that grew) is refused on the stream; exactly 512 KiB is read (and then judged by the decoder).
#[test]
fn a_file_of_512_kib_plus_one_is_refused_unread() {
    assert_eq!(read_capped(Untouchable, MAX_FILE_BYTES + 1), Err(FileRefusal::TooLarge));
    let long = vec![0u8; MAX_FILE_BYTES as usize + 1];
    assert_eq!(read_capped(&long[..], 10), Err(FileRefusal::TooLarge), "the stream is bounded too");
    assert_eq!(read_capped(&long[..MAX_FILE_BYTES as usize], MAX_FILE_BYTES).map(|b| b.len()), Ok(MAX_FILE_BYTES as usize));
    // A real file on disk.
    let dir = std::env::temp_dir().join(format!("axenstax-plan-file-size-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("big.{FILE_EXT}"));
    std::fs::write(&path, &long).unwrap();
    assert_eq!(read_file(&path), Err(FileRefusal::TooLarge));
    assert_eq!(open(&path), Err(FileRefusal::TooLarge));
    assert_eq!(decode(&long), Err(FileRefusal::TooLarge));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Decision 6 — the bounded decoder: a wrong magic or file version, a cut file, a trailing byte, a length
/// that runs past the file, and more than 32 ancestors are each refused; a good file decodes.
#[test]
fn the_decoder_refuses_bad_lengths_trailing_bytes_and_too_many_ancestors() {
    let good = Incoming { plan: body(2, ""), mark: None, ancestors: Vec::new() };
    let bytes = encode_incoming(&good).unwrap();
    assert_eq!(decode(&bytes).map(|i| i.plan.cells.len()), Ok(2));
    let mut wrong_magic = bytes.clone();
    wrong_magic[0] = b'B';
    assert_eq!(decode(&wrong_magic), Err(FileRefusal::Malformed));
    let mut newer = bytes.clone();
    newer[4] = FILE_VERSION + 1;
    assert_eq!(decode(&newer), Err(FileRefusal::Malformed));
    assert_eq!(decode(&bytes[..bytes.len() - 1]), Err(FileRefusal::Malformed), "cut short");
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(decode(&trailing), Err(FileRefusal::Malformed), "a trailing byte");
    // The name's length (first field after the Plan's version byte) set past the file.
    let mut long_name = bytes.clone();
    long_name[6..14].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(decode(&long_name), Err(FileRefusal::Malformed), "a length past the file");
    let many = Incoming { ancestors: vec![None; MAX_ANCESTORS + 1], ..good.clone() };
    assert_eq!(decode(&encode_incoming(&many).unwrap()), Err(FileRefusal::Malformed), "33 ancestors");
    let full = Incoming { ancestors: vec![None; MAX_ANCESTORS], ..good };
    assert_eq!(decode(&encode_incoming(&full).unwrap()).map(|i| i.ancestors.len()), Ok(MAX_ANCESTORS));
    assert_eq!(decode(b"AXP"), Err(FileRefusal::Malformed));
    assert_eq!(decode(b""), Err(FileRefusal::Malformed));
}

/// T5 — admission refuses a body that is not sound: out-of-bounds cells, air, an unknown block, no cells, a
/// size past 32.
#[test]
fn admission_refuses_an_unsound_body() {
    let unsound = |f: &dyn Fn(&mut PlanData)| {
        let mut p = body(2, "");
        f(&mut p);
        admit(Incoming { plan: p, mark: None, ancestors: Vec::new() })
    };
    assert!(unsound(&|_| {}).is_ok());
    assert_eq!(unsound(&|p| p.cells[0].rx = 5), Err(FileRefusal::Unsound));
    assert_eq!(unsound(&|p| p.cells[0].block_id = crate::block::AIR), Err(FileRefusal::Unsound));
    assert_eq!(unsound(&|p| p.cells[0].block_id = u16::MAX), Err(FileRefusal::Unsound));
    assert_eq!(unsound(&|p| p.cells.clear()), Err(FileRefusal::Unsound));
    assert_eq!(unsound(&|p| p.width = 33), Err(FileRefusal::Unsound));
    assert_eq!(unsound(&|p| p.kind = PlanKind::Art).map(|a| a.plan.kind), Ok(PlanKind::Art), "the kind stays");
}

/// S9-1 fix round (review major) — a Work Plaque or a Ribbon is never an item, so no Plan carries one: admission
/// strips both from a file's body (as capture leaves them out), and a body of nothing else is refused as unsound;
/// an export writes the body without them.
#[test]
fn admission_and_export_strip_never_item_cells() {
    let with = |ids: &[crate::block::BlockId]| {
        let mut p = body(2, "");
        p.height = 2;
        for (n, id) in ids.iter().enumerate() {
            p.cells.push(CapturedCell { rx: n as u8, ry: 1, rz: 0, block_id: *id, meta: 0 });
        }
        p
    };
    let never = [crate::block::WORK_PLAQUE, crate::block::RIBBON];
    let admitted = admit(Incoming { plan: with(&never), mark: None, ancestors: Vec::new() }).expect("admitted");
    assert_eq!(admitted.plan.cells.len(), 2, "the two stones, and neither never-item cell");
    assert!(admitted.plan.cells.iter().all(|c| !crate::works::never_an_item(c.block_id)));
    let mut only = with(&never);
    only.cells.retain(|c| crate::works::never_an_item(c.block_id));
    assert_eq!(admit(Incoming { plan: only, mark: None, ancestors: Vec::new() }).map(|_| ()), Err(FileRefusal::Unsound), "nothing else: unsound");
    let bytes = encode(&with(&never), &PlanTables::default()).expect("exported");
    let back = decode(&bytes).expect("decoded");
    assert_eq!(back.plan.cells.len(), 2, "the file holds the stones only");
    assert!(back.plan.cells.iter().all(|c| !crate::works::never_an_item(c.block_id)), "and no never-item cell");
}

/// No money or earning word in what a file refusal says.
#[test]
fn the_file_words_carry_no_money_word() {
    use crate::copy_lint::{banned_in, BANNED_MONEY_WORDS};
    for r in [FileRefusal::TooLarge, FileRefusal::Unreadable, FileRefusal::Malformed, FileRefusal::Unsound] {
        assert!(banned_in(r.words(), BANNED_MONEY_WORDS).is_empty(), "{}", r.words());
    }
}

/// A marked `body(2, ..)` and the tables that vouch for its mark (`secret` byte `n`).
fn vouched_marked(n: u8) -> (PlanData, PlanTables, crate::plan_mark::Mark) {
    let mut b = [0u8; 32];
    b[0] = n;
    b[31] = 1;
    let secret = crate::plan_mark::MarkSecret::from_bytes(b);
    let mut plan = body(2, "Marked");
    plan.set_mark(secret.key().unwrap());
    let design = crate::plan_wash::design_hash(&plan);
    let m = crate::plan_mark::sign_mark(&secret, &design).unwrap();
    let mut tables = PlanTables::default();
    tables.marks.insert(m.key, crate::plan_tables::MarkRow { design_hash: design, sig: m.sig, ancestors: Vec::new() });
    (plan, tables, m)
}

/// S6b-2 fix F1 (review major 2) — the `.axeplan` bytes are unchanged: a vouched mark's key still goes on the
/// file's body (pinned against the bytes built by hand), and only the packet-86 body leaves it off.
#[test]
fn a_files_body_keeps_its_key_and_an_uploads_body_carries_none() {
    let (plan, tables, m) = vouched_marked(3);
    let mut keyed = file_form(&plan, &[]);
    keyed.set_mark(m.key);
    let by_hand = encode_incoming(&Incoming { plan: keyed, mark: Some(m), ancestors: Vec::new() }).unwrap();
    assert_eq!(encode(&plan, &tables).unwrap(), by_hand, "the local file's bytes are byte-unchanged");
    let (blob, form) = upload_body(&plan, &tables).unwrap();
    let payload = crate::plan_keep::inflate_bounded(&blob, MAX_FILE_BYTES).unwrap();
    let up: Incoming = bincode::deserialize(&payload).unwrap();
    assert_eq!(up.mark, Some(m), "the key and signature travel in Incoming.mark");
    assert_eq!(up.plan.mark, None, "the uploaded body carries no key");
    assert_eq!(up.plan, file_form(&up.plan, &up.ancestors), "file form exactly");
    assert_eq!(form, crate::plan::marker(&up.plan));
    // An unmarked Plan's two bodies are the same.
    let bare = body(2, "Bare");
    let (blob, _) = upload_body(&bare, &PlanTables::default()).unwrap();
    let up: Incoming = bincode::deserialize(&crate::plan_keep::inflate_bounded(&blob, MAX_FILE_BYTES).unwrap()).unwrap();
    let file = encode(&bare, &PlanTables::default()).unwrap();
    assert_eq!(file[MAGIC.len() + 1..], bincode::serialize(&up).unwrap()[..]);
}

/// Tier 3 S14 — a named file (version 2) carries the maker's signed statement after the body: every reader
/// still reads the Plan ([`decode`] drops the name), [`decode_named`] keeps it, and the name checks out only
/// for the maker's own statement over this Plan's design and mark (`plan_name::named_by`).
#[test]
fn a_named_file_reads_as_a_plan_and_names_only_its_maker() {
    use nostr::{JsonUtil as _, Keys};
    let (plan, tables, m) = vouched_marked(5);
    let plain = encode(&plan, &tables).unwrap();
    let admitted = admit(decode(&plain).unwrap()).unwrap();
    let design = crate::plan_wash::design_hash(&admitted.plan);
    let maker = Keys::generate();
    let mut b = [0u8; 32];
    b[0] = 5;
    b[31] = 1;
    let secret = crate::plan_mark::MarkSecret::from_bytes(b);
    let statement = |design: &[u8; 32]| {
        let proof = crate::plan_mark::sign_name(&secret, design, &maker.public_key().to_bytes()).unwrap();
        crate::plan_name::statement(maker.public_key(), design, &m.key, &proof)
            .unwrap()
            .sign_with_keys(&maker)
            .unwrap()
            .as_json()
    };
    let named = encode_named(&plan, &tables, &statement(&design)).unwrap();
    assert_eq!(named[MAGIC.len()], NAMED_FILE_VERSION);
    assert_eq!(decode(&named).unwrap(), decode(&plain).unwrap(), "the same Plan, the name dropped");
    assert_eq!(decode_named(&plain).unwrap().1, None, "a version-1 file has no name");
    assert!(decode_named(&named).unwrap().1.is_some());
    assert_eq!(crate::plan_name::named_by(&named), Some(maker.public_key().to_bytes()));
    assert_eq!(crate::plan_name::named_by(&plain), None);
    // A statement over another design names nobody here.
    let wrong = encode_named(&plan, &tables, &statement(&[0xEE; 32])).unwrap();
    assert_eq!(crate::plan_name::named_by(&wrong), None);
    // The name is only ever a key: nothing it carries is typed text the Plan shows.
    assert_eq!(admit(decode(&named).unwrap()).unwrap().plan, admitted.plan);
    // A file version this build does not know is refused.
    let mut later = named.clone();
    later[MAGIC.len()] = 3;
    assert_eq!(decode(&later), Err(FileRefusal::Malformed));
}
