//! S10a G1 tests: `can`, grants, limits.

use nostr::{EventBuilder, Keys, Kind, Tag};

use super::*;
use crate::admin::test_rig::{now, Rig};
use crate::admin::{Body, RecordError, ADMIN_RECORD_KIND};

fn persona() -> (Keys, PlayerRef) {
    let k = Keys::generate();
    let p = PlayerRef::Persona(k.public_key());
    (k, p)
}

/// Every step-up line is its own exhaustive arm, so a new capability cannot skip these tests.
fn every_capability() -> Vec<Capability> {
    Capability::ALL
        .into_iter()
        .inspect(|c| match c {
            Capability::NameTravels
            | Capability::TravelBeyondContacts
            | Capability::Sats
            | Capability::ChatAnyone
            | Capability::LanPlay => {}
        })
        .collect()
}

/// Decision 6: default deny. On a machine with an admin, no line is open to a persona or a seat
/// with no persona without a grant (`LanPlay` included); a `Sats` grant is refused even from an
/// admin, and `can` never allows `Sats`.
#[test]
fn every_capability_is_denied_without_a_grant() {
    let mut rig = Rig::new("deny-default");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    for cap in every_capability() {
        assert!(!rig.can(child, cap), "{cap:?} without a grant");
        assert!(!rig.can(PlayerRef::NoPersona, cap), "{cap:?} for a seat with no persona");
        assert!(!rig.can(PlayerRef::Persona(admin.public_key()), cap), "{cap:?} for the admin, ungranted");
    }
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    assert_eq!(
        rig.grant(&admin, Some(child_pk), Capability::Sats, GrantScope::Standing).unwrap_err(),
        RecordError::ReservedCapability
    );
    assert!(!rig.can(child, Capability::Sats));
    // And every other line opens with its own grant only.
    rig.grant(&admin, None, Capability::LanPlay, GrantScope::Standing).unwrap();
    assert!(rig.can(PlayerRef::NoPersona, Capability::LanPlay));
    assert!(!rig.can(child, Capability::ChatAnyone));
}

/// Decision 6: a grant is made only inside the capability module, from a record the verifier
/// accepted. Grants never come from bytes on disk that did not verify (a forged signature, a field
/// edited after signing, an unsigned row), and nothing else in the crate builds one.
#[test]
fn no_code_outside_the_verifier_can_make_a_grant() {
    let mut rig = Rig::new("grant-ctor");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };

    // A real grant, then three forgeries of it written straight into grants.json.
    let good = rig.signed(
        &admin,
        Body::Grant { subject: Some(child_pk), capability: Capability::ChatAnyone, scope: GrantScope::Standing, expires: None },
    );
    let mut edited: serde_json::Value = serde_json::to_value(&good).unwrap();
    edited["tags"][3][1] = serde_json::Value::String("name-travels".into()); // the cap tag
    let mut bad_sig = serde_json::to_value(&good).unwrap();
    bad_sig["sig"] = serde_json::Value::String("00".repeat(64));
    let stranger = Keys::generate();
    let by_stranger = rig.signed(
        &stranger,
        Body::Grant { subject: Some(child_pk), capability: Capability::TravelBeyondContacts, scope: GrantScope::Standing, expires: None },
    );
    let file = serde_json::json!({"version": 1, "records": [edited, bad_sig, by_stranger]});
    std::fs::write(&rig.paths.grants, serde_json::to_vec(&file).unwrap()).unwrap();
    rig.restart();
    for cap in every_capability() {
        assert!(!rig.can(child, cap), "{cap:?} from a forged row");
    }
    assert!(grants(rig.store.household()).is_empty());

    // `Grant`'s fields are private, so the compiler already keeps its literal inside this module.
    // Belt and braces: the only struct literal of `Grant` in the crate is in `Grant::from_verified`,
    // every call of it is in this module, and `VerifiedRecord` is built only in
    // `admin::verify_record`.
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut grant_literals = Vec::new();
    let mut ctor_calls = Vec::new();
    let mut record_literals = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(src)];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && path.file_name().is_some_and(|n| n != "capability_tests.rs")
            {
                let text = std::fs::read_to_string(&path).unwrap();
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                // The Signet contacts sync has its own, unrelated `Grant` (a contacts pairing).
                if path.components().any(|c| c.as_os_str() == "signet_contacts") {
                    continue;
                }
                for (i, line) in text.lines().enumerate() {
                    if line.contains("Some(Grant {") || line.contains("= Grant {") || line.contains("(Grant {") {
                        grant_literals.push(format!("{name}:{}", i + 1));
                    }
                    if line.contains("Grant::from_verified") && !line.trim_start().starts_with("//") {
                        ctor_calls.push(format!("{name}:{}", i + 1));
                    }
                    if line.contains("VerifiedRecord {") && !line.contains("struct VerifiedRecord") && !line.contains("impl") {
                        record_literals.push(format!("{name}:{}", i + 1));
                    }
                }
            }
        }
    }
    assert_eq!(grant_literals.len(), 1, "Grant literals: {grant_literals:?}");
    assert!(grant_literals[0].starts_with("capability.rs:"), "{grant_literals:?}");
    assert!(ctor_calls.iter().all(|c| c.starts_with("capability.rs:")), "{ctor_calls:?}");
    assert_eq!(record_literals.len(), 1, "VerifiedRecord literals: {record_literals:?}");
    assert!(record_literals[0].starts_with("verify.rs:"), "{record_literals:?}"); // admin/verify.rs
}

/// Decision 6: a grant signed by anyone who is not an admin of this machine is refused when
/// offered and ignored when found on disk; a grant from an admin who is later removed stops.
#[test]
fn a_grant_signed_by_a_non_admin_is_ignored() {
    let mut rig = Rig::new("non-admin-grant");
    let admin = Keys::generate();
    let (child_keys, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.claim(&admin).unwrap();
    // The child signs a grant for themself.
    assert_eq!(
        rig.grant(&child_keys, Some(child_pk), Capability::ChatAnyone, GrantScope::Standing).unwrap_err(),
        RecordError::NotAnAdmin
    );
    assert!(!rig.can(child, Capability::ChatAnyone));
    // Written into grants.json by hand: still nothing.
    let forged = rig.signed(
        &child_keys,
        Body::Grant { subject: Some(child_pk), capability: Capability::ChatAnyone, scope: GrantScope::Standing, expires: None },
    );
    let file = serde_json::json!({"version": 3, "records": [{"seq": 50, "event": forged}]});
    std::fs::write(&rig.paths.grants, serde_json::to_vec(&file).unwrap()).unwrap();
    rig.restart();
    assert!(!rig.store.household().restricted(), "a whole record that does not count is skipped, not damage");
    assert!(!rig.can(child, Capability::ChatAnyone));

    // A second admin grants, then is removed: the grant stops with their membership.
    let second = Keys::generate();
    rig.add(&admin, Body::AdminAdd { subject: second.public_key(), ask_each_time: false }).unwrap();
    rig.grant(&second, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    assert!(rig.can(child, Capability::NameTravels));
    rig.add(&admin, Body::AdminRemove { subject: second.public_key() }).unwrap();
    assert!(!rig.can(child, Capability::NameTravels));
    // Limits, approvals and the approval switch from a non-admin count for nothing either.
    let stranger = Keys::generate();
    assert_eq!(rig.add(&stranger, Body::ApprovalSwitch { on: false }).unwrap_err(), RecordError::NotAnAdmin);
    assert_eq!(
        rig.add(&stranger, Body::Approve { subject: child_pk, contact: None }).unwrap_err(),
        RecordError::NotAnAdmin
    );
    assert!(approval_switch_on(rig.store.household()));
    assert!(!approved(rig.store.household(), &child_pk, None));
}

/// Decision 6: every grant is one line. A record naming two capabilities is refused (it is not
/// "the first one wins"), there is no "everything" capability, and a grant of one line opens that
/// line only, for that persona only.
#[test]
fn there_is_no_grant_that_opens_more_than_one_line() {
    let mut rig = Rig::new("one-line");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let (_k2, sibling) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };

    let req = rig.request(Body::Grant {
        subject: Some(child_pk),
        capability: Capability::ChatAnyone,
        scope: GrantScope::Standing,
        expires: None,
    });
    let mut rows = req.tag_rows();
    rows.insert(3, vec!["cap".into(), Capability::NameTravels.name().into()]);
    let two = EventBuilder::new(Kind::Custom(ADMIN_RECORD_KIND), req.readable())
        .tags(rows.into_iter().map(|r| Tag::parse(r).unwrap()))
        .custom_created_at(nostr::Timestamp::from(req.created_at))
        .sign_with_keys(&admin)
        .unwrap();
    assert_eq!(rig.store.add_record(two).unwrap_err(), RecordError::MoreThanOneLine);
    for word in ["all", "everything", "*", "any"] {
        assert!(Capability::parse(word).is_none(), "{word}");
    }
    for cap in every_capability() {
        assert!(!rig.can(child, cap));
    }

    for granted in every_capability().into_iter().filter(|c| !c.is_reserved() && !c.is_machine_wide()) {
        let mut rig = Rig::new(&format!("one-line-{}", granted.name()));
        rig.claim(&admin).unwrap();
        rig.grant(&admin, Some(child_pk), granted, GrantScope::Standing).unwrap();
        for cap in every_capability() {
            assert_eq!(rig.can(child, cap), cap == granted, "{granted:?} opened {cap:?}?");
            assert!(!rig.can(sibling, cap), "{granted:?} for the child opened {cap:?} for a sibling");
        }
    }
    // A machine-wide line names no persona, and a persona line must name one.
    let mut rig = Rig::new("one-line-shape");
    rig.claim(&admin).unwrap();
    assert!(matches!(rig.grant(&admin, Some(child_pk), Capability::LanPlay, GrantScope::Standing), Err(RecordError::Malformed(_))));
    assert!(matches!(rig.grant(&admin, None, Capability::ChatAnyone, GrantScope::Standing), Err(RecordError::Malformed(_))));
}

/// Decision 10 / §7.5: limits only tighten. A limit line can only be `off`; no limit (machine-wide
/// or per player, any combination) makes any capability or limit allowed where it was not, and a
/// limits record from a non-admin does nothing.
#[test]
fn a_limit_can_only_turn_things_off() {
    let admin = Keys::generate();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    // Granted lines, so a limit has something to turn off.
    let setup = |name: &str| {
        let mut rig = Rig::new(name);
        rig.claim(&admin).unwrap();
        for cap in [Capability::ChatAnyone, Capability::NameTravels, Capability::TravelBeyondContacts] {
            rig.grant(&admin, Some(child_pk), cap, GrantScope::Standing).unwrap();
        }
        rig
    };
    let mut base = setup("limits-base");
    let before: Vec<bool> = every_capability().into_iter().map(|c| base.can(child, c)).collect();
    for l in Limit::ALL {
        assert!(allowed(base.store.household(), &child, l), "{l:?} is allowed by default");
    }
    for (i, l) in Limit::ALL.into_iter().enumerate() {
        for subject in [None, Some(child_pk)] {
            let mut rig = setup(&format!("limits-{i}-{}", subject.is_some()));
            rig.add(&admin, Body::Limits { subject, off: [l].into(), guests: None }).unwrap();
            for (cap, was) in every_capability().into_iter().zip(&before) {
                let now_can = rig.can(child, cap);
                assert!(!now_can || *was, "limit {l:?} raised {cap:?}");
            }
            for other in Limit::ALL {
                assert_eq!(allowed(rig.store.household(), &child, other), other != l, "{l:?} vs {other:?}");
            }
        }
    }
    // The tighter wins: machine-wide and own limits both apply; a seat with no persona takes the
    // machine-wide ones.
    let mut rig = setup("limits-both");
    rig.add(&admin, Body::Limits { subject: None, off: [Limit::Railway].into(), guests: None }).unwrap();
    rig.add(&admin, Body::Limits { subject: Some(child_pk), off: [Limit::TypedChat].into(), guests: None }).unwrap();
    let h = &rig.store.household().clone();
    assert!(!allowed(h, &child, Limit::Railway) && !allowed(h, &child, Limit::TypedChat));
    assert!(!allowed(h, &PlayerRef::NoPersona, Limit::Railway));
    assert!(allowed(h, &PlayerRef::NoPersona, Limit::TypedChat));
    assert!(!rig.can(child, Capability::ChatAnyone) && !rig.can(child, Capability::TravelBeyondContacts));
    assert!(rig.can(child, Capability::NameTravels));
    // There is no "on" line.
    let req = rig.request(Body::Limits { subject: None, off: Default::default(), guests: None });
    let mut rows = req.tag_rows();
    rows.push(vec!["on".into(), Limit::Railway.name().into()]);
    let on = EventBuilder::new(Kind::Custom(ADMIN_RECORD_KIND), req.readable())
        .tags(rows.into_iter().map(|r| Tag::parse(r).unwrap()))
        .custom_created_at(nostr::Timestamp::from(req.created_at))
        .sign_with_keys(&admin)
        .unwrap();
    assert!(matches!(rig.store.add_record(on), Err(RecordError::Malformed(_))));
    // A non-admin's limits record does nothing (and cannot lift the admin's).
    let stranger = Keys::generate();
    assert_eq!(
        rig.add(&stranger, Body::Limits { subject: Some(child_pk), off: Default::default(), guests: None }).unwrap_err(),
        RecordError::NotAnAdmin
    );
    assert!(!allowed(rig.store.household(), &child, Limit::TypedChat));
    assert_eq!(guest_level(rig.store.household()), GuestLevel::LocalOnly, "guests default to local game only");
}

/// §7.5: `Once` lasts until the game closes. It is held in memory, never written, and one found
/// in grants.json (written by hand) is not honoured after a restart; a standing grant survives.
#[test]
fn once_ends_when_the_game_closes() {
    let mut rig = Rig::new("once");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&admin, Some(child_pk), Capability::ChatAnyone, GrantScope::Once).unwrap();
    rig.grant(&admin, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    assert!(rig.can(child, Capability::ChatAnyone));
    let on_disk = std::fs::read_to_string(&rig.paths.grants).unwrap();
    assert!(!on_disk.contains("chat-anyone"), "a Once grant is never written");
    rig.restart();
    assert!(!rig.can(child, Capability::ChatAnyone), "Once ends when the game closes");
    assert!(rig.can(child, Capability::NameTravels), "Standing survives");

    // Copied into grants.json by hand as a correctly shaped row (its sequence number and the
    // signed record), a Once grant is still not honoured, while the file stays readable and the
    // standing grant beside it still works (S10a review: a bare event would make the whole file
    // unreadable and pass for the wrong reason).
    let once = rig.signed(
        &admin,
        Body::Grant { subject: Some(child_pk), capability: Capability::ChatAnyone, scope: GrantScope::Once, expires: None },
    );
    rig.append_unchecked(once);
    rig.restart();
    assert!(!rig.store.household().restricted(), "the row is well formed: the household still reads");
    assert!(rig.can(child, Capability::NameTravels), "the standing grant still works");
    assert!(!rig.can(child, Capability::ChatAnyone), "a Once grant read from disk is not honoured");
}

/// S10a review fix D-R1: a revoke of the `Once` copy of a line ends the `Always` copy too, and it
/// stays ended after a restart, when the `Once` target row is gone. A revoke that finds its line
/// from its target brings the standing grant back here. A bare revoke of a grant (one that names
/// no line) is refused.
#[test]
fn revoking_once_keeps_always_withdrawn_after_a_restart() {
    let mut rig = Rig::new("revoke-once-line");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&admin, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    rig.grant(&admin, Some(child_pk), Capability::NameTravels, GrantScope::Once).unwrap();
    let once_id = grants(rig.store.household()).iter().find(|g| g.scope() == GrantScope::Once).unwrap().id();

    let install = rig.store.install_id();
    let bare = crate::admin::test_rig::sign_with(&admin, &crate::admin::Request::new(&install, now(), Body::Revoke { record: once_id }));
    assert!(matches!(rig.store.add_record(bare), Err(RecordError::Malformed(_))), "a bare revoke of a grant is refused");

    rig.add(&admin, Body::Revoke { record: once_id }).unwrap();
    assert!(
        rig.store.household().records().iter().any(|r| matches!(
            r.body(),
            Body::RevokeGrant { subject: Some(s), capability: Capability::NameTravels, .. } if *s == child_pk
        )),
        "the revoke names its line"
    );
    assert!(!rig.can(child, Capability::NameTravels), "neither copy is left");
    rig.restart();
    assert!(!rig.can(child, Capability::NameTravels), "the standing grant stays withdrawn after a restart");
    assert!(!rig.store.household().restricted());
}

/// S10a review fix D-R1: admin A revokes admin B's grant while A's own grant for the same line
/// stands, then removes B. The removal ends B's grant (the revoke's target), and the line stays
/// withdrawn: A's grant does not come back.
#[test]
fn a_revoke_holds_when_its_target_ended_with_its_admin() {
    let mut rig = Rig::new("revoke-removed-target");
    let (a, b) = (Keys::generate(), Keys::generate());
    rig.claim(&a).unwrap();
    rig.add(&a, Body::AdminAdd { subject: b.public_key(), ask_each_time: false }).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&a, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    rig.grant(&b, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    let b_grant = grants(rig.store.household()).iter().find(|g| g.signer() == b.public_key()).unwrap().id();
    rig.add(&a, Body::Revoke { record: b_grant }).unwrap();
    assert!(!rig.can(child, Capability::NameTravels), "control: the line is withdrawn");
    rig.add(&a, Body::AdminRemove { subject: b.public_key() }).unwrap();
    for restart in [false, true] {
        if restart {
            rig.restart();
        }
        assert!(!rig.can(child, Capability::NameTravels), "A's grant stays withdrawn (restart {restart})");
    }
}

/// Decision 6: with no admin nothing is offered as a step up anywhere, no grant can be made (there
/// is no admin to sign one), every step-up line is closed, and only `LanPlay` is open (with no
/// grant, as today).
#[test]
fn an_install_with_no_admin_offers_no_step_up() {
    let mut rig = Rig::new("no-admin");
    let (k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    let h = &rig.store.household().clone();
    assert!(!h.has_admin());
    for cap in every_capability() {
        assert!(!offers_step_up(h, cap), "{cap:?} offered with no admin");
        assert_eq!(rig.can(child, cap), cap == Capability::LanPlay, "{cap:?}");
    }
    assert!(rig.can(PlayerRef::NoPersona, Capability::LanPlay));
    assert_eq!(
        rig.grant(&k, Some(child_pk), Capability::ChatAnyone, GrantScope::Standing).unwrap_err(),
        RecordError::NotAnAdmin
    );
    // Once an admin exists, the lines are offered (never `Sats`, and not `ChatAnyone` until
    // grants travel on the wire) and `LanPlay` closes.
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let h = &rig.store.household().clone();
    for cap in every_capability() {
        let expected = !matches!(cap, Capability::Sats | Capability::ChatAnyone);
        assert_eq!(offers_step_up(h, cap), expected, "{cap:?}");
    }
    assert!(!rig.can(PlayerRef::NoPersona, Capability::LanPlay));
}

/// Decision 7: `can` is evaluated at each use. A revoke withdraws its grant at the next question,
/// with no restart, and stays withdrawn after one; an expired grant stops too.
#[test]
fn a_revoke_withdraws_the_grant_at_the_next_question() {
    let mut rig = Rig::new("revoke");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&admin, Some(child_pk), Capability::ChatAnyone, GrantScope::Standing).unwrap();
    assert!(rig.can(child, Capability::ChatAnyone));
    let id = grants(rig.store.household())[0].id();
    rig.add(&admin, Body::Revoke { record: id }).unwrap();
    assert!(!rig.can(child, Capability::ChatAnyone), "a revoke takes effect at once");
    rig.restart();
    assert!(!rig.can(child, Capability::ChatAnyone));
    // An expired grant.
    rig.add(
        &admin,
        Body::Grant { subject: Some(child_pk), capability: Capability::NameTravels, scope: GrantScope::Standing, expires: Some(now() - 1) },
    )
    .unwrap();
    assert!(!rig.can(child, Capability::NameTravels));
}

/// G1-fix (F12): `PlansOut` limits file export only (checked at the export); an in-world claim of
/// past marks checks the `NameTravels` grant on its own.
#[test]
fn plans_out_limits_file_export_only() {
    let mut rig = Rig::new("plans-out");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&admin, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    rig.add(&admin, Body::Limits { subject: Some(child_pk), off: [Limit::PlansOut].into(), guests: None }).unwrap();
    assert!(rig.can(child, Capability::NameTravels), "the in-world claim still works");
    assert!(!allowed(rig.store.household(), &child, Limit::PlansOut), "the export checks the limit");
    assert_eq!(Capability::NameTravels.limited_by(), None);
}

/// S10a review fix D-R11: three revokes whose target is not a grant on the line they sign: one
/// naming a limits row as the grant it stops (its readable line says it stops a permission), a
/// plain revoke of that row, and a revoke of a grant that names another line than the grant's.
fn wrong_revokes(name: &str) -> (Rig, PlayerRef, BTreeSet<Limit>, Vec<nostr::Event>) {
    let mut rig = Rig::new(name);
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&admin, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    rig.grant(&admin, Some(child_pk), Capability::ChatAnyone, GrantScope::Standing).unwrap();
    let off: BTreeSet<Limit> = [Limit::PlansOut].into_iter().collect();
    rig.add(&admin, Body::Limits { subject: Some(child_pk), off: off.clone(), guests: None }).unwrap();
    let h = rig.store.household().clone();
    let limits_id = h.records().iter().find(|r| matches!(r.body(), Body::Limits { .. })).unwrap().id();
    let travels_id = grants(&h).iter().find(|g| g.capability() == Capability::NameTravels).unwrap().id();
    let wrong = vec![
        rig.signed(
            &admin,
            Body::RevokeGrant { record: limits_id, subject: Some(child_pk), capability: Capability::NameTravels },
        ),
        rig.signed(&admin, Body::Revoke { record: limits_id }),
        rig.signed(
            &admin,
            Body::RevokeGrant { record: travels_id, subject: Some(child_pk), capability: Capability::ChatAnyone },
        ),
    ];
    (rig, child, off, wrong)
}

/// The limit and both grants are in force, and the household reads.
fn all_in_force(rig: &mut Rig, child: PlayerRef, off: &BTreeSet<Limit>, when: &str) {
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    let h = rig.store.household().clone();
    assert!(!h.restricted(), "{when}: ignored, not damage");
    assert_eq!(&own_limits(&h, Some(&child_pk)), off, "{when}: the limit stays in force");
    assert!(rig.can(child, Capability::NameTravels), "{when}: the named grant stays");
    assert!(rig.can(child, Capability::ChatAnyone), "{when}: the other line stays");
}

/// S10a review fix D-R11, at the store: a revoke whose target is not a grant on its line (a limits
/// row, or a grant on another line) is refused when it is kept, and the limit stays in force.
#[test]
fn a_revoke_naming_a_limits_row_is_refused() {
    let (mut rig, child, off, wrong) = wrong_revokes("revoke-limits-refused");
    for ev in wrong {
        assert!(
            matches!(rig.store.add_record(ev), Err(RecordError::Malformed(_))),
            "a revoke whose target is not a grant on its line is refused"
        );
    }
    all_in_force(&mut rig, child, &off, "refused");
}

/// S10a review fix D-R11, in the fold: the same revokes written into grants.json by hand count
/// for nothing. The limit stays in force and neither grant is withdrawn.
#[test]
fn a_revoke_naming_a_limits_row_on_disk_leaves_the_limit_in_force() {
    let (mut rig, child, off, wrong) = wrong_revokes("revoke-limits-on-disk");
    for ev in wrong {
        rig.append_unchecked(ev);
    }
    rig.restart();
    all_in_force(&mut rig, child, &off, "on disk");
}

/// A household with one admin, a standing grant of `NameTravels` to a child, and a `RevokeGrant`
/// that signs that line but names the admin's own claim (a membership row, which is on disk and
/// not among the records the fold keeps) as the grant it stops (S10a review fix D-R23).
fn membership_revoke(name: &str) -> (Rig, Keys, PlayerRef, nostr::Event) {
    let mut rig = Rig::new(name);
    let admin = Keys::generate();
    let claim = rig.signed(&admin, Body::AdminClaim { ask_each_time: false });
    let claim_id = claim.id;
    rig.store.add_record(claim).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    rig.grant(&admin, Some(child_pk), Capability::NameTravels, GrantScope::Standing).unwrap();
    let revoke = rig.signed(
        &admin,
        Body::RevokeGrant { record: claim_id, subject: Some(child_pk), capability: Capability::NameTravels },
    );
    assert!(rig.can(child, Capability::NameTravels), "the grant is in force to start with");
    (rig, admin, child, revoke)
}

/// S10a review fix D-R23, at the store: a revoke of a grant that names a membership row is refused
/// when it is kept, and the line it signs stays in force (a membership row is not "absent").
#[test]
fn a_revoke_naming_a_membership_row_is_refused() {
    let (mut rig, _admin, child, revoke) = membership_revoke("revoke-membership-refused");
    assert!(
        matches!(rig.store.add_record(revoke), Err(RecordError::Malformed(_))),
        "a revoke naming a membership row is refused"
    );
    assert!(rig.can(child, Capability::NameTravels), "the grant stays");
    assert!(!rig.store.household().restricted(), "refused, not damage");
}

/// S10a review fix D-R23, in the fold: the same revoke written into grants.json by hand is ignored,
/// and the line stays as it was. A revoke naming an id that is in no record at all still ends the
/// line it signs (D-R1), so the rule for an absent target is intact.
#[test]
fn a_revoke_naming_a_membership_row_on_disk_leaves_the_line_in_force() {
    let (mut rig, admin, child, revoke) = membership_revoke("revoke-membership-on-disk");
    rig.append_unchecked(revoke);
    rig.restart();
    assert!(!rig.store.household().restricted(), "ignored, not damage");
    assert!(rig.can(child, Capability::NameTravels), "the line stays in force");
    let PlayerRef::Persona(child_pk) = child else { unreachable!() };
    let absent = Body::RevokeGrant {
        record: nostr::EventId::all_zeros(),
        subject: Some(child_pk),
        capability: Capability::NameTravels,
    };
    rig.add(&admin, absent).unwrap();
    assert!(!rig.can(child, Capability::NameTravels), "control: an id in no record still ends its line");
}

fn copy_on(to: &Keys, subject: nostr::PublicKey) -> Body {
    Body::ChatCopy { subject, to: Some(to.public_key()), relays: vec!["wss://family.example".to_string()] }
}

/// GC-1: a `chat-copy` record turns a persona's copy on, `to: None` turns it off, the latest wins,
/// and it is one persona's line only.
#[test]
fn chat_copy_is_on_off_and_the_latest_wins() {
    let mut rig = Rig::new("chat-copy");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let (_k2, sibling) = persona();
    let (PlayerRef::Persona(child), PlayerRef::Persona(sibling)) = (child, sibling) else { unreachable!() };
    assert_eq!(chat_copy(rig.store.household(), &child), None, "no record, no copy");
    rig.add(&admin, copy_on(&admin, child)).unwrap();
    let (to, relays) = chat_copy(rig.store.household(), &child).expect("on");
    assert_eq!(to, admin.public_key());
    assert_eq!(relays, vec!["wss://family.example".to_string()]);
    assert_eq!(chat_copy(rig.store.household(), &sibling), None, "one persona's line only");
    rig.add(&admin, Body::ChatCopy { subject: child, to: None, relays: Vec::new() }).unwrap();
    assert_eq!(chat_copy(rig.store.household(), &child), None, "off");
    // A second admin copies to themselves: the latest record wins, and it survives a restart.
    let second = Keys::generate();
    rig.add(&admin, Body::AdminAdd { subject: second.public_key(), ask_each_time: false }).unwrap();
    rig.add(&admin, copy_on(&admin, child)).unwrap();
    rig.add(&second, copy_on(&second, child)).unwrap();
    rig.restart();
    assert_eq!(chat_copy(rig.store.household(), &child).map(|l| l.0), Some(second.public_key()), "latest wins");
    // A removed admin's copy ends with them; the earlier line of the admin who stays stands again.
    rig.add(&admin, Body::AdminRemove { subject: second.public_key() }).unwrap();
    assert_eq!(chat_copy(rig.store.household(), &child).map(|l| l.0), Some(admin.public_key()), "a removed admin reads nothing");
}

/// GC-1: a non-admin's record is refused and counts for nothing; a record with no relay, a
/// non-`wss` relay, AxeNStax's own relay or more than three is refused; an unreadable household is
/// no copy (a broken file never forces a copy on).
#[test]
fn chat_copy_needs_an_admin_good_relays_and_a_readable_household() {
    let mut rig = Rig::new("chat-copy-refused");
    let admin = Keys::generate();
    rig.claim(&admin).unwrap();
    let (_k, child) = persona();
    let PlayerRef::Persona(child) = child else { unreachable!() };
    let stranger = Keys::generate();
    assert_eq!(rig.add(&stranger, copy_on(&stranger, child)).unwrap_err(), RecordError::NotAnAdmin);
    assert_eq!(chat_copy(rig.store.household(), &child), None);
    let bad = |relays: &[&str]| Body::ChatCopy {
        subject: child,
        to: Some(admin.public_key()),
        relays: relays.iter().map(|r| r.to_string()).collect(),
    };
    for relays in [
        &[][..],
        &["ws://family.example"][..],
        &["wss://relay.trotters.cc"][..],
        &["wss://a.example", "wss://b.example", "wss://c.example", "wss://d.example"][..],
        &["wss://a.example", "wss://a.example"][..],
    ] {
        assert!(
            matches!(rig.add(&admin, bad(relays)), Err(RecordError::Malformed(_))),
            "{relays:?} is refused"
        );
    }
    let off_with_relays = Body::ChatCopy { subject: child, to: None, relays: vec!["wss://a.example".into()] };
    assert!(matches!(rig.add(&admin, off_with_relays), Err(RecordError::Malformed(_))));
    rig.add(&admin, copy_on(&admin, child)).unwrap();
    assert!(chat_copy(rig.store.household(), &child).is_some(), "control");
    std::fs::write(&rig.paths.grants, b"not json").unwrap();
    rig.restart();
    assert!(rig.store.household().restricted());
    assert_eq!(chat_copy(rig.store.household(), &child), None, "unreadable: no copy");
}
