//! Village Places (Tier 3 spec §3.2).
//!
//! In a world whose pace is not 0 every worldgen village becomes a Place, keyed by the chunk
//! column of its generated anchor. Anchors appear as the world is explored, so the Places step
//! (S1 step 4) calls [`make_village_places`] every step with the anchors in sorted grid order,
//! and the check runs again for any village whose blocker has since been forgotten. Only the
//! authority calls it: a joined client generates villages to draw them and makes no Place.
//! Pure: no `World`.

use super::state::{Place, PlaceKey, PlaceKind, Places, MAX_PLACES};

/// Make a Village Place, with the next incarnation, for each anchor (already in sorted grid
/// order) that has none, when its 9 x 9 overlaps no Place of any kind (a removed one included)
/// and the world is below `MAX_PLACES`. An anchor that is blocked is skipped, never queued: the
/// earlier Place stands and a later step asks again. At `MAX_PLACES`, or with no incarnation
/// left, no village becomes a Place. Returns how many Places it made. A pace of 0 makes none.
pub fn make_village_places(places: &mut Places, pace: u8, anchors: &[PlaceKey]) -> usize {
    if pace == 0 {
        return 0;
    }
    let mut made = 0;
    for &key in anchors {
        if places.places.len() >= MAX_PLACES || places.next_incarnation == u32::MAX {
            break;
        }
        if places.places.contains_key(&key) || places.overlaps_any(key) {
            continue;
        }
        let incarnation = places.next_incarnation;
        places.next_incarnation = incarnation.saturating_add(1);
        places.places.insert(key, Place::new(key, PlaceKind::Village, incarnation));
        made += 1;
    }
    made
}

/// The Place key of a village anchor given in block coordinates (`World::village_anchors`'
/// `[x, y, z]`): the chunk column of the anchor.
pub fn anchor_key(anchor: [i32; 3]) -> PlaceKey {
    PlaceKey::new(PlaceKey::column_of(anchor[0]), PlaceKey::column_of(anchor[2]))
}
