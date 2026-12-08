//! Tier 3 S10a (G4a): the grown-ups page. The model is driven directly; the page is drawn by its
//! real code in a headless egui context and its painted text read back. Records are signed with
//! local keys (no network, no signer app); every file lives on a fresh temporary profile.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use nostr::{Event, Keys, ToBech32};
use signet_nip46_client::PersistedSession;

use super::*;
use crate::admin::test_rig::{fresh_dir, now, sign_with, write_system_record};
use crate::admin_ui;
use crate::capability::Capability;
use crate::look_alike::Known;

/// Signs a confirmed request at once with a local key, and counts every request it is handed.
struct LocalSigner {
    keys: Keys,
    started: Arc<AtomicUsize>,
    out: Option<Result<Event, String>>,
}

impl RecordSigner for LocalSigner {
    fn start(&mut self, confirmed: Confirmed) {
        self.started.fetch_add(1, Ordering::SeqCst);
        self.out = Some(pollster::block_on(admin::sign_request_with(&self.keys, confirmed.request())));
    }
    fn poll(&mut self) -> Option<Result<Event, String>> {
        self.out.take()
    }
}

struct Fixture {
    page: AdminPage,
    started: Arc<AtomicUsize>,
    dir: PathBuf,
    paths: PagePaths,
}

fn paths_in(dir: &std::path::Path, system: Option<PathBuf>) -> PagePaths {
    PagePaths {
        admin: AdminPaths::in_profile(&dir.join("profile"), system),
        session: dir.join("profile").join("admin_session.json"),
        root: dir.to_path_buf(),
    }
}

/// A page on a fresh profile whose signer holds `signs_as`.
fn fixture(name: &str, signs_as: &Keys, system: Option<PathBuf>) -> Fixture {
    let dir = fresh_dir(&format!("page-{name}"));
    let paths = paths_in(&dir, system);
    let started = Arc::new(AtomicUsize::new(0));
    let signer = LocalSigner { keys: signs_as.clone(), started: started.clone(), out: None };
    let page = AdminPage::with(paths.clone(), Box::new(signer));
    Fixture { page, started, dir, paths }
}

/// Show `body`, say yes, and let the signer answer.
fn sign(page: &mut AdminPage, body: Body) {
    assert!(page.show(body, now()));
    page.confirm();
    page.tick(now());
    assert_eq!(page.note(), Some(&Note::Saved), "kept");
}

/// `admin` claims through the page, as the first grown-up would.
fn claimed(name: &str, admin: &Keys) -> Fixture {
    let mut f = fixture(name, admin, None);
    f.page.paired_for_test(admin.public_key());
    sign(&mut f.page, Body::AdminClaim { ask_each_time: false });
    f
}

fn painted(output: &egui::FullOutput) -> Vec<String> {
    fn walk(shape: &egui::epaint::Shape, out: &mut Vec<String>) {
        match shape {
            egui::epaint::Shape::Text(t) => out.push(t.galley.text().to_string()),
            egui::epaint::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    output.shapes.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

/// The page's body drawn by its real code (a tall screen, so nothing is scrolled out of view).
fn drawn(page: &mut AdminPage, known: &Known) -> Vec<String> {
    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 6000.0))),
        ..Default::default()
    };
    let mut last = Vec::new();
    for _ in 0..3 {
        last = painted(&ctx.run(input(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| admin_ui::draw(ui, page, known, &[], now()));
        }));
    }
    last
}

fn says(text: &[String], want: &str) -> bool {
    text.iter().any(|t| t.contains(want))
}

/// Decision 1 ("what the admin sees"): a change is shown first, with who signs, what, how long and
/// the check words, and nothing reaches the signer until the admin presses Sign. The record kept is
/// the one shown. A page that signs as soon as a change is picked fails here.
#[test]
fn the_record_is_signed_only_after_the_admin_confirms_what_was_shown() {
    let admin = Keys::generate();
    let mut f = fixture("confirm", &admin, None);
    f.page.paired_for_test(admin.public_key());
    assert!(f.page.show(Body::AdminClaim { ask_each_time: true }, now()));
    let shown = f.page.shown().expect("the claim is shown").request.clone();
    for _ in 0..3 {
        f.page.tick(now());
    }
    let text = drawn(&mut f.page, &Known::default());
    assert_eq!(f.started.load(Ordering::SeqCst), 0, "nothing goes to the signer before Sign: {text:?}");
    assert!(!f.page.household().has_admin(), "nothing is kept before Sign");
    for want in [
        admin_ui::CONFIRM_HEADING.to_string(),
        shown.sentence(),
        format!("{}: {}", admin_ui::CHECK_WORDS, shown.check_phrase()),
        format!("{}: {}", admin_ui::SIGNED_BY, admin::short_key(&admin.public_key())),
        format!("{}: yes", admin_ui::ASK_EACH_TIME),
        admin_ui::SIGN.to_string(),
    ] {
        assert!(says(&text, &want), "the confirmation shows {want:?}: {text:?}");
    }

    f.page.confirm();
    assert_eq!(f.started.load(Ordering::SeqCst), 1, "Sign hands the shown request to the signer once");
    f.page.tick(now());
    assert_eq!(f.page.note(), Some(&Note::Saved));
    let h = f.page.household();
    assert!(h.is_admin(&admin.public_key()));
    assert!(h.membership().asks_each_time(&admin.public_key()), "the shown option is the one kept");
    let kept = std::fs::read_to_string(&f.paths.admin.user).unwrap();
    assert!(kept.contains(&shown.check_phrase()), "the record kept carries the check words shown");

    // Nothing shown: Sign does nothing. A cancelled change never reaches the signer.
    f.page.confirm();
    assert!(f.page.show(Body::ApprovalSwitch { on: false }, now()));
    f.page.decline();
    f.page.confirm();
    f.page.tick(now());
    assert_eq!(f.started.load(Ordering::SeqCst), 1, "a cancelled change is never signed");
    assert!(crate::capability::approval_switch_on(&f.page.household()));
}

/// Decision 6: the page offers each step-up line on its own, and never the reserved slot or
/// `ChatAnyone` (decision 8): neither is drawn, and neither can be built as a grant.
#[test]
fn the_grown_ups_page_offers_no_sats_or_chat_anyone_line() {
    let admin = Keys::generate();
    let mut f = claimed("lines", &admin);
    let child = Keys::generate().public_key();
    f.page.form.player_npub = child.to_bech32().unwrap();
    let h = f.page.household();
    assert_eq!(
        capability::page_lines(&h),
        vec![Capability::NameTravels, Capability::TravelBeyondContacts, Capability::LanPlay]
    );
    for cap in [Capability::Sats, Capability::ChatAnyone] {
        for scope in [GrantScope::Once, GrantScope::Standing] {
            assert!(grant_body(&h, Some(child), cap, scope).is_none(), "{cap:?} for a player");
            assert!(grant_body(&h, None, cap, scope).is_none(), "{cap:?} for the computer");
        }
    }
    assert!(grant_body(&h, None, Capability::NameTravels, GrantScope::Standing).is_none(), "a player's line names a player");
    assert!(grant_body(&h, Some(child), Capability::LanPlay, GrantScope::Standing).is_none(), "a machine line names nobody");
    let text = drawn(&mut f.page, &Known::default());
    // D-G4a-1: every grant is offered once and always.
    assert!(says(&text, admin_ui::ONCE) && says(&text, admin_ui::ALWAYS), "{text:?}");
    for cap in [Capability::NameTravels, Capability::TravelBeyondContacts, Capability::LanPlay] {
        assert!(says(&text, cap.line()), "{cap:?} is offered: {text:?}");
    }
    for cap in [Capability::Sats, Capability::ChatAnyone] {
        assert!(!says(&text, cap.line()), "{cap:?} is never drawn: {text:?}");
    }

    // With no admin, nothing is offered at all.
    let nobody = fixture("lines-none", &admin, None);
    let mut page = nobody.page;
    assert!(capability::page_lines(&page.household()).is_empty());
    let text = drawn(&mut page, &Known::default());
    assert!(!says(&text, admin_ui::PERMISSIONS), "{text:?}");
}

/// Decision 2: the permissions pairing keeps its own session file and nothing else: the player's
/// session file, cached identity and published owner are untouched, and the page's code never
/// reaches for the player's sign-in.
#[test]
fn the_permissions_pairing_never_signs_the_player_in() {
    use crate::signet::native_signer;
    let dir = fresh_dir("pairing");
    let file = dir.join("profile").join("admin_session.json");
    let admin = Keys::generate();
    let persisted = PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.invalid", Keys::generate().public_key().to_hex()),
        scope: Some(admin::permissions_scope()),
    };
    let player_session = native_signer::session_path();
    let player_identity = native_signer::identity_path();

    finish_pairing(&file, &persisted, &admin.public_key()).expect("kept");
    let kept = native_signer::load_session_from(&file).unwrap().expect("its own file");
    assert_eq!(kept.app_secret_key, persisted.app_secret_key);
    assert_eq!(kept.scope, Some(admin::permissions_scope()));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    assert_ne!(
        native_signer::current_owner_pubkey(),
        Some(admin.public_key().to_hex()),
        "the permissions pairing signs nobody in"
    );
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_default();
    assert!(!read(&player_session).contains(&persisted.app_secret_key), "the player's session file is not this pairing");
    assert!(!read(&player_identity).contains(&admin.public_key().to_hex()), "nor is the player's cached identity");

    // A session not paired for the admin kind alone is never kept here.
    for scope in [Some(native_signer::play_scope()), None] {
        let other = dir.join(format!("other-{}.json", scope.is_some()));
        let wrong = PersistedSession { scope, ..persisted.clone() };
        assert!(finish_pairing(&other, &wrong, &admin.public_key()).is_err());
        assert!(!other.exists());
    }

    // The page never reaches for the player's sign-in.
    let src = include_str!("admin_page.rs");
    for banned in ["complete_sign_in", "publish_owner", "cache_identity", "native_signin::start", "MANAGER"] {
        assert!(!src.contains(banned), "admin_page.rs names {banned}");
    }
}

/// Decision 10: a `limits` record replaces the whole set for its subject, so a switch the admin
/// changes is signed together with every other line as it stands (and the guests setting with
/// the whole-computer limits). A player's own set is not merged with the computer's.
#[test]
fn toggling_one_limit_signs_the_whole_set() {
    let admin = Keys::generate();
    let mut f = claimed("limits", &admin);
    sign(
        &mut f.page,
        Body::Limits { subject: None, off: [Limit::TypedChat].into_iter().collect(), guests: Some(GuestLevel::Off) },
    );
    let h = f.page.household();
    assert_eq!(
        limits_toggled(&h, None, Limit::Railway),
        Body::Limits {
            subject: None,
            off: [Limit::TypedChat, Limit::Railway].into_iter().collect(),
            guests: Some(GuestLevel::Off)
        }
    );
    assert_eq!(
        limits_toggled(&h, None, Limit::TypedChat),
        Body::Limits { subject: None, off: BTreeSet::new(), guests: Some(GuestLevel::Off) }
    );
    assert_eq!(
        guests_set(&h, GuestLevel::LocalAndGrants),
        Body::Limits {
            subject: None,
            off: [Limit::TypedChat].into_iter().collect(),
            guests: Some(GuestLevel::LocalAndGrants)
        }
    );
    let child = Keys::generate().public_key();
    let own = limits_toggled(&h, Some(child), Limit::PlansOut);
    assert_eq!(own, Body::Limits { subject: Some(child), off: [Limit::PlansOut].into_iter().collect(), guests: None });
    sign(&mut f.page, own);
    let railway = limits_toggled(&f.page.household(), None, Limit::Railway);
    sign(&mut f.page, railway);
    let h = f.page.household();
    let player = capability::PlayerRef::Persona(child);
    assert_eq!(
        capability::limits_for(&h, &player),
        [Limit::TypedChat, Limit::Railway, Limit::PlansOut].into_iter().collect(),
        "both sets hold, and the earlier line stayed off"
    );
    assert_eq!(capability::guest_level(&h), GuestLevel::Off, "the guests setting rode along");
}

/// A player's "Ask" (G2b) is answered on the page: "Say no" takes it; a signed yes approves the
/// persona and takes it.
#[test]
fn a_players_ask_is_answered_on_the_page_and_then_taken() {
    let admin = Keys::generate();
    let mut f = claimed("ask", &admin);
    let child = Keys::generate().public_key();
    let install = f.page.household().install_id().unwrap().to_string();
    let ask = Request::new(&install, now(), Body::Approve { subject: child, contact: None });

    crate::persona_gate::ask(ask.clone());
    assert!(f.page.show_ask(ask.clone()));
    assert_eq!(f.page.shown().unwrap().request, ask, "the Ask is shown as the player's game made it");
    f.page.decline();
    assert_ne!(crate::persona_gate::pending_ask(), Some(ask.clone()), "a no answers the Ask");
    assert_eq!(f.started.load(Ordering::SeqCst), 1, "only the claim was signed");
    assert!(!capability::approved(&f.page.household(), &child, None));

    crate::persona_gate::ask(ask.clone());
    assert!(f.page.show_ask(ask.clone()));
    f.page.confirm();
    f.page.tick(now());
    assert_eq!(f.page.note(), Some(&Note::Saved));
    assert!(capability::approved(&f.page.household(), &child, None), "the yes is kept");
    assert_ne!(crate::persona_gate::pending_ask(), Some(ask), "and the Ask is taken");
}

/// The page in each household state: no admin (the claim question), an admin (the controls), the
/// whole-computer record (no membership controls), a paired signer that is not an admin, and an
/// unreadable record (the plain line, no controls). Every state carries the advice, the known
/// limits and the recovery line.
#[test]
fn the_page_draws_each_household_state() {
    let admin = Keys::generate();
    let common = [admin_ui::ALWAYS_ADVICE, admin_ui::NO_HOST_PROOF, admin_ui::CHILD_REFUSED, admin::RECOVERY_TEXT];
    // The footer describes the rules of an administered computer, so a computer with no admin has
    // none (R3, and its pinned-server line is the exception D-G3a-3 gives).
    let footer = [admin_ui::NO_HOST_PROOF, admin_ui::CHILD_REFUSED, admin::RECOVERY_TEXT];

    let mut none = fixture("state-none", &admin, None);
    let text = drawn(&mut none.page, &Known::default());
    assert!(says(&text, admin_ui::CLAIM_QUESTION) && says(&text, admin_ui::I_DO) && says(&text, admin_ui::NOT_NOW));
    assert!(!says(&text, admin_ui::ADMINS), "{text:?}");
    assert!(says(&text, admin_ui::ALWAYS_ADVICE), "the advice is not the footer's");
    footer.iter().for_each(|l| assert!(!says(&text, l), "no admin, no footer: {l}"));

    let mut ours = claimed("state-admin", &admin);
    let text = drawn(&mut ours.page, &Known::default());
    for want in [admin_ui::ADMINS, admin_ui::ADD_ADMIN, admin_ui::SWITCH, admin_ui::EVERYONE, admin_ui::YESES] {
        assert!(says(&text, want), "{want}: {text:?}");
    }
    assert!(!says(&text, admin_ui::CLAIM_QUESTION));
    assert!(!says(&text, admin_ui::REMOVE), "the last admin has no Remove");
    common.iter().for_each(|l| assert!(says(&text, l), "{l}"));

    let other = Keys::generate();
    ours.page.paired_for_test(other.public_key());
    let text = drawn(&mut ours.page, &Known::default());
    assert!(says(&text, admin_ui::NOT_AN_ADMIN));
    assert!(!says(&text, admin_ui::ADMINS) && !says(&text, admin_ui::EVERYONE), "{text:?}");
    footer.iter().for_each(|l| assert!(says(&text, l), "{l}"));

    let sys_dir = fresh_dir("state-system-record");
    let sys = sys_dir.join("admin.json");
    let claim = sign_with(&admin, &Request::new("install-1", now(), Body::AdminClaim { ask_each_time: false }));
    write_system_record(&sys, "install-1", &[claim]);
    let mut locked = fixture("state-system", &admin, Some(sys));
    locked.page.paired_for_test(admin.public_key());
    let text = drawn(&mut locked.page, &Known::default());
    assert!(says(&text, admin_ui::WHOLE_COMPUTER) && says(&text, admin_ui::ADMINS), "{text:?}");
    assert!(!says(&text, admin_ui::ADD_ADMIN) && !says(&text, admin_ui::REMOVE), "{text:?}");
    assert!(says(&text, admin_ui::EVERYONE), "the other records are still the page's");
    footer.iter().for_each(|l| assert!(says(&text, l), "{l}"));

    let mut broken = claimed("state-unreadable", &admin);
    std::fs::write(&broken.paths.admin.grants, b"not json").unwrap();
    let text = drawn(&mut broken.page, &Known::default());
    assert!(says(&text, admin_ui::UNREADABLE), "{text:?}");
    for gone in [admin_ui::ADMINS, admin_ui::EVERYONE, admin_ui::CLAIM_QUESTION] {
        assert!(!says(&text, gone), "{gone}: {text:?}");
    }
    footer.iter().for_each(|l| assert!(says(&text, l), "{l}"));
}

/// R3 (D-G3a-3): the footer's line on host proof says a pinned server is book-checked only for a
/// player who isn't an admin, and claims no more than the rule in `join_rules::verdict`.
#[test]
fn the_footer_names_the_pinned_server_exception_and_claims_what_the_rule_does() {
    use crate::join_rules::{verdict, Arm, Here};
    let text = admin_ui::NO_HOST_PROOF;
    assert!(text.contains("operator's key") && text.contains("only for a player who isn't an admin"), "{text}");
    assert!(text.contains("an invite"), "{text}");

    // The rule it describes: on a computer with an admin, a pinned server whose operator is not
    // one of the player's contacts is refused for a non-admin and goes ahead for an admin.
    let admin = Keys::generate();
    let mut f = claimed("footer-rule", &admin);
    let operator = Keys::generate().public_key().to_bytes();
    let child = Keys::generate().public_key();
    let h = f.page.household();
    let arm = Arm::PinnedServer { operator };
    assert!(verdict(arm, &Here::of(h.clone(), Some(child), Vec::new(), now())).is_err(), "a child is book-checked");
    assert_eq!(verdict(arm, &Here::of(h, Some(admin.public_key()), Vec::new(), now())), Ok(()), "an admin is not");
}

/// D-G2a-3: an old Signet contacts list that could not be read when it was carried stops hosting
/// for every player. The host refusal and the page say so and how it is cleared, and an admin
/// clears it from the page (a paired signer that is not an admin cannot).
#[test]
fn an_unreadable_carried_list_says_why_hosting_stopped_and_an_admin_clears_it() {
    use crate::contacts::SignetBlocks;
    use crate::signet_contacts::ui::{CARRIED_UNREADABLE, HOST_REFUSED};
    let admin = Keys::generate();
    let mut f = claimed("carried", &admin);
    assert_eq!(SignetBlocks::Unreadable.for_new_host_at(&f.dir), Err(HOST_REFUSED.to_string()), "nothing carried");
    let carried = f.dir.join("profile").join(persona_store::CARRIED_BLOCKS);
    std::fs::write(&carried, br#"{"v":1,"unreadable":true}"#).unwrap();
    assert_eq!(SignetBlocks::Unreadable.for_new_host_at(&f.dir), Err(CARRIED_UNREADABLE.to_string()));
    assert!(f.page.carried_unreadable());
    let text = drawn(&mut f.page, &Known::default());
    assert!(says(&text, CARRIED_UNREADABLE) && says(&text, admin_ui::CLEAR_CARRIED), "{text:?}");

    let stranger_keys = Keys::generate();
    let signer = LocalSigner { keys: stranger_keys.clone(), started: Arc::new(AtomicUsize::new(0)), out: None };
    let mut stranger = AdminPage::with(f.paths.clone(), Box::new(signer));
    stranger.paired_for_test(stranger_keys.public_key());
    stranger.clear_carried();
    stranger.confirm();
    stranger.tick(now());
    assert!(matches!(stranger.note(), Some(Note::ClearRefused(_))), "{:?}", stranger.note());
    assert!(f.page.carried_unreadable(), "a signer that is not an admin clears nothing");

    f.page.clear_carried();
    f.page.confirm();
    f.page.tick(now());
    assert_eq!(f.page.note(), Some(&Note::Cleared));
    assert!(!f.page.carried_unreadable());
    assert_eq!(SignetBlocks::Unreadable.for_new_host_at(&f.dir), Err(HOST_REFUSED.to_string()));
}

/// Decision 12 on the page: a player whose name looks like another you know is called out where the
/// page names them, and in the confirmation of a change for them.
#[test]
fn the_page_and_its_confirmation_call_out_a_look_alike() {
    let admin = Keys::generate();
    let mut f = claimed("look-alike", &admin);
    let (sam, other) = (Keys::generate().public_key(), Keys::generate().public_key());
    let mut known = Known::default();
    known.add(sam.to_bytes(), "Sam");
    known.add(other.to_bytes(), "S\u{0430}m");
    let warning = crate::look_alike::sentence("Sam", &other.to_bytes());
    f.page.form.player_npub = other.to_bech32().unwrap();
    let text = drawn(&mut f.page, &known);
    assert!(says(&text, &warning), "the player's line: {text:?}");
    assert!(f.page.show(Body::Approve { subject: other, contact: None }, now()));
    let text = drawn(&mut f.page, &known);
    assert!(says(&text, &format!("S\u{0430}m: {warning}")), "the confirmation: {text:?}");
}

// ─── D-G4a-2: the claim question ─────────────────────────────────────────────

/// The claim question's file on a fixture's profile.
fn asked_file(dir: &std::path::Path) -> PathBuf {
    dir.join("profile").join("claim_question_asked")
}

/// D-G4a-2 (§7.3): on a machine with no admin, the first sign-in asks "Set up grown-up controls on
/// this computer?" once. It waits on screen until it is answered; either answer records "asked" in
/// the per-user data (never the household's files); and it is not asked again, by the next game,
/// at a later sign-in, or for another persona. A signed-out player (or a guest seat) is never
/// asked. A question that ignores the "asked" record asks again here.
#[test]
fn the_claim_question_is_asked_once_on_a_machine_with_no_admin() {
    let admin = Keys::generate();
    let mut f = fixture("claim-question-none", &admin, None);
    let file = asked_file(&f.dir);
    let (me, sibling) = (Keys::generate().public_key(), Keys::generate().public_key());
    let mut q = ClaimQuestion::at(file.clone());
    let h = f.page.household();
    assert!(!h.has_admin(), "control: no admin");
    assert!(!q.look(&h, None), "signed out, or a guest seat: never asked");
    assert!(q.look(&h, Some(me)), "the first sign-in asks");
    assert!(q.look(&h, Some(me)) && q.waiting(), "it waits on screen until it is answered");

    let ctx = egui::Context::default();
    let mut text = Vec::new();
    for _ in 0..3 {
        text = painted(&ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| admin_ui::claim_question_body(ui));
        }));
    }
    for want in [admin_ui::CLAIM_PROMPT, admin_ui::SET_UP, admin_ui::NOT_NOW] {
        assert!(says(&text, want), "{want}: {text:?}");
    }

    q.answer();
    assert!(!q.waiting(), "answered");
    assert!(file.exists(), "\"asked\" is recorded in the per-user data");
    assert!(!f.paths.admin.user.exists() && !f.paths.admin.grants.exists(), "the household's files are untouched");
    assert!(!q.look(&h, None) && !q.look(&h, Some(me)), "not asked again at the next sign-in");

    let mut next_game = ClaimQuestion::at(file.clone());
    assert!(!next_game.look(&h, Some(me)), "nor by the next game");
    assert!(!next_game.look(&h, Some(sibling)), "nor for another persona");
    assert!(!f.page.household().has_admin(), "and it claimed nothing");
}

/// D-G4a-2: never asked on an administered machine (an admin, the whole-computer record, admin
/// records that cannot be read), whoever signs in; an admin appearing while it waits takes it away;
/// and nothing is recorded, since it was never answered.
#[test]
fn the_claim_question_is_never_asked_on_an_administered_machine() {
    let admin = Keys::generate();
    let me = Keys::generate().public_key();

    let mut ours = claimed("claim-question-admin", &admin);
    let h = ours.page.household();
    let mut q = ClaimQuestion::at(asked_file(&ours.dir));
    assert!(!q.look(&h, Some(me)), "a player signs in on a claimed computer");
    assert!(!q.look(&h, Some(admin.public_key())), "the admin signs in");

    let sys_dir = fresh_dir("claim-question-system-record");
    let sys = sys_dir.join("admin.json");
    let claim = sign_with(&admin, &Request::new("install-1", now(), Body::AdminClaim { ask_each_time: false }));
    write_system_record(&sys, "install-1", &[claim]);
    let mut whole = fixture("claim-question-system", &admin, Some(sys));
    let h = whole.page.household();
    assert!(!ClaimQuestion::at(asked_file(&whole.dir)).look(&h, Some(me)), "the whole-computer record");

    let mut broken = fixture("claim-question-unreadable", &admin, None);
    std::fs::create_dir_all(broken.dir.join("profile")).unwrap();
    std::fs::write(&broken.paths.admin.user, b"not json").unwrap();
    let h = broken.page.household();
    assert!(h.locked(), "control: the admin record cannot be read");
    assert!(!ClaimQuestion::at(asked_file(&broken.dir)).look(&h, Some(me)), "unreadable admin records");

    let mut later = fixture("claim-question-claimed-meanwhile", &admin, None);
    let mut q = ClaimQuestion::at(asked_file(&later.dir));
    assert!(q.look(&later.page.household(), Some(me)), "control: asked with no admin");
    later.page.paired_for_test(admin.public_key());
    sign(&mut later.page, Body::AdminClaim { ask_each_time: false });
    assert!(!q.look(&later.page.household(), Some(me)), "an admin appearing takes it away");

    for dir in [&ours.dir, &whole.dir, &broken.dir, &later.dir] {
        assert!(!asked_file(dir).exists(), "never answered, so nothing is recorded");
    }
}

/// S10a review fix D-R8: two pages (two copies of the game) start from the same settings. One turns
/// a switch off and signs; the other then signs a different change made from the old settings. That
/// replacement is refused with "Another grown-up changed these settings. Check them again." and the
/// first change stays; made again from the current settings it is kept. The same for the guests
/// setting, which rides on the whole-computer limits.
#[test]
fn a_stale_limits_change_does_not_undo_another_grown_ups_change() {
    for first_is_guests in [false, true] {
        let admin = Keys::generate();
        let mut f = claimed(if first_is_guests { "stale-guests" } else { "stale-limits" }, &admin);
        let started = Arc::new(AtomicUsize::new(0));
        let signer = LocalSigner { keys: admin.clone(), started, out: None };
        let mut other = AdminPage::with(f.paths.clone(), Box::new(signer));
        other.paired_for_test(admin.public_key());
        let (h1, h2) = (f.page.household(), other.household());
        let first = if first_is_guests { guests_set(&h1, GuestLevel::Off) } else { limits_toggled(&h1, None, Limit::TypedChat) };
        assert!(f.page.show(first, now()));
        assert!(other.show(limits_toggled(&h2, None, Limit::Railway), now()));
        f.page.confirm();
        f.page.tick(now());
        assert_eq!(f.page.note(), Some(&Note::Saved));
        other.confirm();
        other.tick(now());
        let note = other.note().cloned().expect("a note");
        assert_eq!(note, Note::Refused(RecordError::SettingsChanged), "guests first: {first_is_guests}");
        assert_eq!(admin_ui::note_line(&note), "Another grown-up changed these settings. Check them again.");
        let h = other.household();
        if first_is_guests {
            assert_eq!(capability::guest_level(&h), GuestLevel::Off, "the first change stays");
        } else {
            assert!(capability::own_limits(&h, None).contains(&Limit::TypedChat), "the first change stays");
        }
        assert!(!capability::own_limits(&h, None).contains(&Limit::Railway), "the stale one was not kept");

        // Made again from what is there now, it is kept beside the first.
        sign(&mut other, limits_toggled(&h, None, Limit::Railway));
        let h = other.household();
        assert!(capability::own_limits(&h, None).contains(&Limit::Railway));
        if first_is_guests {
            assert_eq!(capability::guest_level(&h), GuestLevel::Off);
        } else {
            assert!(capability::own_limits(&h, None).contains(&Limit::TypedChat));
        }
    }
}

/// S10a review fix D-R7: with the permissions pairing already connected, "Clear the old Signet
/// blocks" clears nothing and asks the signer nothing until the grown-up has seen the request (with
/// its check words) and said yes; the signed record clears them. The membership is the one on disk
/// when the record is applied: an admin removed after signing clears nothing.
#[test]
fn clearing_the_carried_blocks_is_a_signed_record() {
    let admin = Keys::generate();
    let mut f = claimed("carried-signed", &admin);
    let carried = f.dir.join("profile").join(persona_store::CARRIED_BLOCKS);
    std::fs::write(&carried, br#"{"v":1,"unreadable":true}"#).unwrap();
    let before = f.started.load(Ordering::SeqCst);
    f.page.clear_carried();
    assert!(f.page.carried_unreadable(), "the cached key alone clears nothing");
    assert_eq!(f.started.load(Ordering::SeqCst), before, "and nothing is signed before the yes");
    let shown = f.page.shown().expect("the clear is shown").request.clone();
    assert_eq!(shown.body, Body::ClearCarried);
    assert!(shown.readable().ends_with(&format!("Check words: {}.", shown.check_phrase())));
    f.page.confirm();
    f.page.tick(now());
    assert_eq!(f.page.note(), Some(&Note::Cleared));
    assert!(!f.page.carried_unreadable());

    // Signed by A, then A is removed (by B, through another store) before it is applied.
    std::fs::write(&carried, br#"{"v":1,"unreadable":true}"#).unwrap();
    let b = Keys::generate();
    sign(&mut f.page, Body::AdminAdd { subject: b.public_key(), ask_each_time: false });
    f.page.clear_carried();
    f.page.confirm();
    let mut other = HouseholdStore::open(f.paths.admin.clone());
    let install = other.install_id();
    let remove = other.household().request(&install, now() + 5, Body::AdminRemove { subject: admin.public_key() });
    other.add_record(sign_with(&b, &remove)).unwrap();
    f.page.tick(now());
    assert!(matches!(f.page.note(), Some(Note::ClearRefused(_))), "{:?}", f.page.note());
    assert!(f.page.carried_unreadable(), "a removed admin's clear clears nothing");
}

/// Review should-fix (admin_page.rs:128): the page shows admin A as "Signed by", but the phone now
/// answers for admin B (another copy of the game re-paired). B's record is not kept.
#[test]
fn a_record_signed_by_another_key_than_the_one_shown_is_not_kept() {
    let (a, b) = (Keys::generate(), Keys::generate());
    let mut f = claimed("signed-by", &a);
    sign(&mut f.page, Body::AdminAdd { subject: b.public_key(), ask_each_time: false });
    let signer = LocalSigner { keys: b.clone(), started: Arc::new(AtomicUsize::new(0)), out: None };
    let mut page = AdminPage::with(f.paths.clone(), Box::new(signer));
    page.paired_for_test(a.public_key());
    let child = Keys::generate().public_key();
    assert!(page.show(Body::Approve { subject: child, contact: None }, now()));
    page.confirm();
    page.tick(now());
    assert!(matches!(page.note(), Some(Note::SignerFailed(_))), "{:?}", page.note());
    assert!(!capability::approved(&page.household(), &child, None), "nothing is kept");
}

/// Review should-fix (admin_page.rs:487): a QR pairing cancelled with "Disconnect" while its worker
/// was finishing is never written back, whenever the worker's answer arrives; an answer to a
/// pairing still waiting is kept by the page when it takes it.
#[test]
fn a_cancelled_qr_pairing_is_never_written_back() {
    let admin = Keys::generate();
    let mut f = fixture("pair-cancel", &admin, None);
    let persisted = PersistedSession {
        app_secret_key: Keys::generate().secret_key().to_secret_hex(),
        bunker_uri: format!("bunker://{}?relay=wss%3A%2F%2Frelay.invalid", Keys::generate().public_key().to_hex()),
        scope: Some(admin::permissions_scope()),
    };
    let answer = || PairEvent::Persisted { admin: admin.public_key(), persisted: persisted.clone() };

    let worker = f.page.qr_pairing_for_test();
    f.page.disconnect();
    let _ = worker.send(answer());
    f.page.tick(now());
    assert!(!f.paths.session.exists(), "the cancelled pairing's session is not kept");
    assert_eq!(f.page.pairing(), &Pairing::NotPaired);

    let worker = f.page.qr_pairing_for_test();
    worker.send(answer()).unwrap();
    assert!(!f.paths.session.exists(), "nothing is written before the page takes the answer");
    f.page.tick(now());
    assert!(f.paths.session.exists(), "control: a pairing still waiting is kept");
    assert_eq!(f.page.paired_admin(), Some(admin.public_key()));
}

/// S10a review fix D-R12, the first write: when the signed clear-carried record cannot be kept
/// (grants.json fails to write), nothing is cleared, and the page says it couldn't be saved, not
/// that the signer isn't an admin.
#[test]
fn a_clear_whose_record_cannot_be_saved_clears_nothing() {
    let admin = Keys::generate();
    let mut f = claimed("carried-record-fails", &admin);
    let carried = f.dir.join("profile").join(persona_store::CARRIED_BLOCKS);
    std::fs::write(&carried, br#"{"v":1,"unreadable":true}"#).unwrap();
    f.page.clear_carried();
    f.page.confirm();
    f.page.store().fail_grants_write = Some("the disk is full".to_string());
    f.page.tick(now());
    let line = admin_ui::note_line(f.page.note().expect("a note"));
    assert!(!line.contains(admin_ui::NOT_AN_ADMIN) && line.contains("the disk is full"), "{line}");
    assert!(f.page.carried_unreadable(), "nothing is cleared without its record");
    let grants = std::fs::read_to_string(&f.paths.admin.grants).unwrap_or_default();
    assert!(!grants.contains("clear-carried"), "and no record is kept");
}

/// S10a review fix D-R12, the second write: the record is kept first and the carried file
/// cleared second. When the clear fails, the record stays, the blocks stay (hosting stays
/// stopped), and the page says the blocks couldn't be cleared, not that the signer isn't an
/// admin. The next time the page opens its records, the kept record finishes the clear; opening
/// it again changes nothing.
#[test]
fn a_clear_that_fails_after_its_record_is_kept_finishes_when_the_page_opens_again() {
    let admin = Keys::generate();
    let mut f = claimed("carried-clear-fails", &admin);
    let carried = f.dir.join("profile").join(persona_store::CARRIED_BLOCKS);
    std::fs::write(&carried, br#"{"v":1,"unreadable":true}"#).unwrap();
    f.page.clear_carried();
    f.page.confirm();
    f.page.fail_clear = Some("the blocks file is read-only".to_string());
    f.page.tick(now());
    let line = admin_ui::note_line(f.page.note().expect("a note"));
    assert!(!line.contains(admin_ui::NOT_AN_ADMIN) && line.contains("the blocks file is read-only"), "{line}");
    assert!(f.page.carried_unreadable(), "the blocks stay until the clear finishes");
    let grants = std::fs::read_to_string(&f.paths.admin.grants).unwrap();
    assert!(grants.contains("clear-carried"), "the signed record is kept first");

    for open in 0..2 {
        let signer = LocalSigner { keys: admin.clone(), started: Arc::new(AtomicUsize::new(0)), out: None };
        let mut again = AdminPage::with(f.paths.clone(), Box::new(signer));
        let _ = again.household();
        assert!(!again.carried_unreadable(), "opening the page again finishes the clear (open {open})");
    }
    assert!(!f.page.carried_unreadable());
}

/// S10a review fix D-R24: an unfinished clear signed by an admin who is then removed is not revived
/// when that admin is added again. Opening the page does not clear; a new signed clear does.
#[test]
fn a_pending_clear_does_not_come_back_when_its_admin_is_added_again() {
    let (admin, b) = (Keys::generate(), Keys::generate());
    let mut f = claimed("carried-readd", &admin);
    let carried = f.dir.join("profile").join(persona_store::CARRIED_BLOCKS);
    sign(&mut f.page, Body::AdminAdd { subject: b.public_key(), ask_each_time: false });
    std::fs::write(&carried, br#"{"v":1,"unreadable":true}"#).unwrap();
    f.page.clear_carried();
    f.page.confirm();
    f.page.fail_clear = Some("the blocks file is read-only".to_string());
    f.page.tick(now());
    assert!(matches!(f.page.note(), Some(Note::ClearPending(_))), "{:?}", f.page.note());
    assert!(f.page.carried_unreadable(), "the clear is pending");

    // B removes the admin, then adds them again, through another store.
    let mut other = HouseholdStore::open(f.paths.admin.clone());
    let install = other.install_id();
    let remove = other.household().request(&install, now() + 5, Body::AdminRemove { subject: admin.public_key() });
    other.add_record(sign_with(&b, &remove)).unwrap();
    let add = other.household().request(&install, now() + 6, Body::AdminAdd { subject: admin.public_key(), ask_each_time: false });
    other.add_record(sign_with(&b, &add)).unwrap();

    let signer = LocalSigner { keys: admin.clone(), started: Arc::new(AtomicUsize::new(0)), out: None };
    let mut again = AdminPage::with(f.paths.clone(), Box::new(signer));
    assert!(again.household().is_admin(&admin.public_key()), "the admin is an admin again");
    assert!(again.carried_unreadable(), "opening the page does not run the old clear");

    // Control: a clear signed now clears.
    again.paired_for_test(admin.public_key());
    again.clear_carried();
    again.confirm();
    again.tick(now());
    assert_eq!(again.note(), Some(&Note::Cleared), "{:?}", again.note());
    assert!(!again.carried_unreadable());
}

/// GC-1: "Copy this player's chat to me" signs a copy to the admin over up to three of their own
/// `wss://` relays (AxeNStax's own and plain `ws://` left out), refuses with no usable relay, and
/// when ticked (copied to this admin now) signs it off again.
#[test]
fn the_copy_box_signs_on_and_off() {
    let mut rig = crate::admin::test_rig::Rig::new("copy-box");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let child = Keys::generate().public_key();
    let relays: Vec<String> = ["ws://lan.example", "wss://relay.trotters.cc", "wss://a.example", "wss://b.example", "wss://c.example", "wss://d.example"]
        .iter()
        .map(|r| r.to_string())
        .collect();
    let body = chat_copy_toggled(rig.store.household(), child, admin.public_key(), &relays).unwrap();
    let want = ["wss://a.example", "wss://b.example", "wss://c.example"].map(String::from).to_vec();
    assert_eq!(body, Body::ChatCopy { subject: child, to: Some(admin.public_key()), relays: want });
    assert_eq!(
        chat_copy_toggled(rig.store.household(), child, admin.public_key(), &relays[..2]),
        Err(Note::NoCopyRelays)
    );
    rig.add(&admin, body).unwrap();
    let off = chat_copy_toggled(rig.store.household(), child, admin.public_key(), &relays).unwrap();
    assert_eq!(off, Body::ChatCopy { subject: child, to: None, relays: Vec::new() });
    rig.add(&admin, off).unwrap();
    assert_eq!(crate::capability::chat_copy(rig.store.household(), &child), None);
}
