//! A maker's own side of leaving a drawing in a Library (Spec W §3.7a), for seat 0's signed-in persona: which Plans in
//! the bag are theirs to leave, the mark that travels with one, and the signature a joined host asks for. Native only:
//! the browser keeps no marks.

use std::path::Path;

use crate::persona_store::Owner;
use crate::plan::PlanData;
use crate::plan_file::Admitted;
use crate::plan_mark::{MarkKey, MarkSecrets, ShelfAct, ShelfProof};
use crate::plan_tables::{MarkRow, PlanTables};
use crate::player_slot::PlayerSlot;
use crate::works::library_shelf::{proof, view, ShelfRefusal};
use crate::works_shelf_ui::Own;

/// What a joined maker is told once the host's save holds the drawing.
pub(crate) const LEFT: &str = "Your drawing is on the shelf.";
/// What the owner of the world, or a maker, is told when a drawing has come down.
pub(crate) const TAKEN_DOWN: &str = "The drawing is off the shelf.";

/// A drawing on its way to a joined world's shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// Its upload.
    pub seq: u32,
    /// The Library's Work Plaque.
    pub plaque: [i32; 3],
    pub persona: [u8; 32],
    pub mark: MarkKey,
    pub design: [u8; 32],
    /// The host has the signature: closing the window no longer stops it.
    pub signed: bool,
}

/// What seat 0's shelf window keeps between frames. Dropped at a world change.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShelfDesk {
    pub leaving: Option<Leaving>,
    /// The drawing whose copy was asked for last.
    pub copying: Option<[u8; 32]>,
    pub said: Option<&'static str>,
    /// Whose marks the list below was read for, and the Masters it was read from.
    read_for: Option<([u8; 32], Vec<(usize, MarkKey)>)>,
    own: Vec<Own>,
}

/// The marked Masters in `slot`'s bag. A Plan whose body is still with a host is not one to leave.
fn masters(slot: &PlayerSlot) -> Vec<(usize, MarkKey)> {
    let plan = |at: usize| match &slot.inventory.slot(at)?.item {
        crate::item::Item::Plan(p) if p.is_master && p.marker.is_none() => p.mark,
        _ => None,
    };
    (0..slot.inventory.slots_iter().count()).filter_map(|at| plan(at).map(|mark| (at, mark))).collect()
}

/// The Plan in `slot`'s bag at `at`.
pub(crate) fn plan_at(slot: &PlayerSlot, at: usize) -> Option<&PlanData> {
    match &slot.inventory.slot(at)?.item {
        crate::item::Item::Plan(p) => Some(&**p),
        _ => None,
    }
}

impl ShelfDesk {
    /// The Masters in `slot`'s bag that `owner`'s persona drew on this computer. The secrets file is read again only when
    /// the Masters in the bag, or the persona, are others.
    pub(crate) fn own(&mut self, slot: &PlayerSlot, root: &Path, owner: Owner) -> Vec<Own> {
        let Owner::Persona(persona) = owner else { return Vec::new() };
        let key = (persona, masters(slot));
        if self.read_for.as_ref() != Some(&key) {
            let secrets = MarkSecrets::load(&crate::plan_mark::secrets_path(root, &persona));
            self.own = key
                .1
                .iter()
                .filter(|(_, mark)| secrets.secret_for(mark).is_some())
                .filter_map(|&(at, mark)| Some(Own { slot: at, name: crate::display_text::plan_name(&plan_at(slot, at)?.name), mark: mark.0 }))
                .collect();
            self.read_for = Some(key);
        }
        self.own.clone()
    }
}

/// The mark `persona` put on `plan`, with the designs it came after as far as this computer knows them: from this world's
/// records, else the persona's folio (a joined world's records end with the visit), else signed again with the same
/// secret, which makes the same mark and knows of no earlier design.
pub(crate) fn maker_row(plan: &PlanData, tables: &PlanTables, root: &Path, persona: [u8; 32]) -> Result<(MarkKey, MarkRow), ShelfRefusal> {
    if !plan.is_master {
        return Err(ShelfRefusal::Copy);
    }
    let key = plan.mark.ok_or(ShelfRefusal::NoMark)?;
    let design_hash = crate::plan_wash::design_hash(plan);
    let secrets = MarkSecrets::load(&crate::plan_mark::secrets_path(root, &persona));
    let secret = secrets.secret_for(&key).ok_or(ShelfRefusal::NotYours)?;
    if let (Some(mark), ancestors) = crate::plan_file::vouched_for(&design_hash, Some(key), tables) {
        return Ok((key, MarkRow { design_hash, sig: mark.sig, ancestors }));
    }
    let folio = crate::folio::load(root, Owner::Persona(persona));
    let held = folio.entries().iter().rev().find_map(|e| {
        let mark = e.mark.filter(|m| m.key == key && e.design_hash == design_hash && crate::plan_mark::verify_mark(m, &design_hash))?;
        Some(MarkRow { design_hash, sig: mark.sig, ancestors: e.ancestors.clone() })
    });
    if let Some(row) = held {
        return Ok((key, row));
    }
    let mark = crate::plan_mark::sign_mark(secret, &design_hash).map_err(|_| ShelfRefusal::Failed)?;
    Ok((key, MarkRow { design_hash, sig: mark.sig, ancestors: Vec::new() }))
}

/// What goes to a host to leave `plan`: its body in file form with the maker's mark, and that form's marker.
pub(crate) fn upload_for(plan: &PlanData, tables: &PlanTables, root: &Path, persona: [u8; 32]) -> Result<(Vec<u8>, [u8; 32]), ShelfRefusal> {
    let (key, row) = maker_row(plan, tables, root, persona)?;
    let mut own = PlanTables::default();
    own.marks.insert(key, row);
    crate::plan_file::upload_body(plan, &own).map_err(|_| ShelfRefusal::NotKeepable)
}

/// `plan` with its maker's mark, as a world on this computer takes its row in.
pub(crate) fn admitted_here(plan: &PlanData, tables: &PlanTables, root: &Path, persona: [u8; 32]) -> Result<Admitted, ShelfRefusal> {
    let (key, row) = maker_row(plan, tables, root, persona)?;
    Ok(Admitted { plan: plan.clone(), mark: Some(row.mark(key)), ancestors: row.ancestors })
}

/// The signature for `asked`, when it asks for exactly the drawing this seat chose to leave, as the persona it chose to
/// leave it as. A host that asks for anything else gets nothing.
pub(crate) fn answer_for(leaving: &Leaving, asked: &ShelfProof, root: &Path) -> Result<[u8; 64], ShelfRefusal> {
    let mine = asked.act == ShelfAct::Leave
        && asked.design_hash == leaving.design
        && asked.mark == leaving.mark
        && asked.persona == leaving.persona;
    if !mine {
        return Err(ShelfRefusal::Failed);
    }
    proof::sign(root, Owner::Persona(leaving.persona), asked)
}

/// What a refused upload says in the shelf's window.
pub(crate) fn refusal_words(why: crate::plan_upload_wire::UploadRefusal, detail: u8) -> &'static str {
    use crate::plan_upload_wire::UploadRefusal;
    match why {
        UploadRefusal::Shelf => ShelfRefusal::from_wire(detail).words(),
        UploadRefusal::SignIn => view::SIGN_IN_TO_LEAVE,
        UploadRefusal::NoUploads => view::LEAVE_WHERE_ALWAYS_ON,
        UploadRefusal::OutOfReach => crate::plan_copy::CopyRefusal::OutOfReach.words(),
        why => why.words_with(detail),
    }
}

/// `plan` goes up to the joined host, to be left at the Library whose plaque is at `plaque` as `persona`.
pub(crate) fn send_drawing(
    rc: &mut crate::remote_client::RemoteClient,
    plaque: [i32; 3],
    plan: &PlanData,
    tables: &PlanTables,
    root: &Path,
    persona: [u8; 32],
    generation: u64,
) -> Result<Leaving, &'static str> {
    let mark = plan.mark.ok_or(ShelfRefusal::NoMark.words())?;
    let (blob, form) = upload_for(plan, tables, root, persona).map_err(ShelfRefusal::words)?;
    let purpose = crate::plan_upload_wire::UploadPurpose::Leave { plaque };
    let seq = rc.open_plan_upload(purpose, blob, form, generation).ok_or(crate::plan_upload_wire::UploadRefusal::NotNow.words())?;
    Ok(Leaving { seq, plaque, persona, mark, design: crate::plan_wash::design_hash(plan), signed: false })
}

/// One frame of a drawing on its way: the host's answer first, then its challenge, then the window closing, which stops
/// a drawing not yet signed for. What to tell the seat, once it is settled.
pub(crate) fn leaving_frame(
    desk: &mut Option<Leaving>,
    rc: &mut crate::remote_client::RemoteClient,
    open: bool,
    root: &Path,
) -> Option<&'static str> {
    use crate::plan_upload_client::UploadAnswer;
    let leaving = desk.as_mut()?;
    let upload = rc.plan_upload_mut();
    let (answer, asked) = (upload.take_answer(leaving.seq), upload.take_challenge(leaving.seq));
    if let Some(answer) = answer {
        *desk = None;
        return Some(match answer {
            UploadAnswer::Taken { .. } => LEFT,
            UploadAnswer::Refused { why, detail, .. } => refusal_words(why, detail),
            UploadAnswer::Ready { .. } => ShelfRefusal::Failed.words(),
        });
    }
    if rc.plan_upload_mut().live_seq() != Some(leaving.seq) {
        // Another upload took its place and its answer went with that one's, or the connection is another.
        *desk = None;
        return Some(crate::plan_upload_wire::UploadRefusal::NotNow.words());
    }
    if !open && !leaving.signed {
        rc.cancel_plan_upload();
        *desk = None;
        return None;
    }
    match answer_for(leaving, asked.as_ref()?, root) {
        Ok(sig) => {
            rc.prove_drawing(leaving.seq, sig);
            leaving.signed = true;
            None
        }
        Err(why) => {
            rc.cancel_plan_upload();
            *desk = None;
            Some(why.words())
        }
    }
}
