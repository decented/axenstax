# Rehearsing a Library in a world that stays on

The Library should let an admitted visitor learn a drawing after its designer
has gone home. The visitor still has to choose a site, consider the people who
use it and supply anything their own place lacks. Compare what a builder can do
with the same idea in a lean valley and at a Plentiful town.

The shelf holds only what a maker chooses to leave ([W16, §3.7a](../superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md)).
Nothing is collected from plaques, so the host never has to work out who drew something first.

[W15](../superpowers/specs/2026-11-15-living-world-tier3-works-and-blimp.md)
makes the Library a Great Work in a world that stays on without its owner: on
a Keep or on an ordinary dedicated server. A normal local world can already
keep Plan bodies. The `Keeps` body-store mode alone gives no proof that a world
stays on.

Either runs without a local seat. Since protocol 121 its admitted builders can
raise a Work through the authority it already has: a signed-in joiner places
the Cornerstone and the Keystones, and one of the place's people chooses the
Work. This comes before a Library. It does not build one, and it says nothing
yet about who may keep a drawing.

## Evidence met

The first row below is met by automated tests on a dedicated server, which is
what `--keep-world` runs, with a joined client in both inventory modes
(`hosted_server/works_founders_away_tests.rs`). The founder is a saved persona
who never connects. A newcomer does two kinds of deed, the day turns, and they
choose a Lighthouse and see it raised. Refused placements and stage starts are
counted on both copies of the bag, on the ground and in the world. The world is
saved and opened again with two of the four Keystones set.

Still to see by hand: a real Keep and a real dedicated server with its founder signed out, four people, and
a restart during a stage build paid for from a joined seat.

The shelf's rules are built on the authority's side (`works/library_shelf.rs`) and met by automated tests
(`test_integration/library_shelf.rs`). A joined seat looks, copies, leaves and takes down through the wire against a
dedicated server with a raised Library (`hosted_server/library_shelf_tests.rs`), and the window's words and presses are
checked at phone, tablet and desktop sizes (`works_shelf_ui_tests.rs`). Every row below still needs its run on a real Keep and a real dedicated server.

| Row | What the tests show | Still open |
|---|---|---|
| Its maker left it | A plaque copy, a Library copy, an unmarked Plan and somebody else's marked Plan are refused. An old signature, one from another world, Place, persona or act, and a "Show this is mine" signature keep nothing. A finished building reaches no shelf. The list has no name and no count. A joined maker leaves a drawing the host had never heard of; a replayed, late or foreign signature leaves nothing. | Two people on two computers |
| Build on what they find | A capture with the Library copy as its parent is the visitor's own, records the parent and can be left in turn. A plaque copy offers no parent. | The comparison window beside a Library copy |
| Change their mind | The maker by recorded persona, or by proof under another, and the owner can take it down. A founder cannot. Held copies and the building's plaque still work. The same from a joined seat, and a save that fails puts the drawing back. | The owner, on their own computer |
| The last plaque | With every plaque gone and the world reopened, the body has the same design and a copy leaves it as it was. | A Keep restarted with the designer offline |
| A lost or refused save | A refused save and a stop before the save both leave nothing. A save that commits and then fails is told as saved, and the next open finds it so. Nobody else can answer the old challenge. The maker tries again and there is one drawing. | A cut during the file write itself |
| Room for everyone | One visitor fills half a shelf and the next still leaves a drawing. All the shelves hold half of the world's share for Plans, with a plaque standing or broken. A save past either keeps every drawing. | Several visitors over an evening |
| Independent worlds | An export, an import and a fork keep the drawings and hold no maker's key or mark on the shelf. The owner's archive keeps them. | Prices and admission across a real line |

## Evidence needed before retaining drawings

| Evidence on the server | How to check it |
|---|---|
| The builder can make the particular Work change. | Use the normal joined placement path. Exercise the founder, a player who earned local standing and a visiting builder on the same site. Check the authority applies the same place, stage and item rules as a local Work. Restart halfway through a paid step and count the inventory and built blocks. |
| A drawing is there because its maker left it. | Leave an original as its maker. Try the same with a borrowed plaque copy, a Library copy and a drawing someone else made, and expect each to be refused. Replay an old signature, use one made for another Keep and one made by another persona, and expect nothing kept. Finish a building and check nothing reaches the shelf. The shelf never displays a name or a count. |
| A visitor can build on what they find. | Take a Library copy, change the building and capture it with the copy as its parent. The new drawing belongs to the visitor. Repeat with a plaque copy and expect no parent to be offered. |
| A maker can change their mind. | Take a drawing down. New copies stop. Copies already held, buildings and later drawings still work. Check a founder cannot take down another person's drawing. The world's owner can, with the world open on their own computer: in play neither a Keep nor a dedicated server knows who its owner is. |
| The drawing can survive the loss of its last plaque. | Leave the drawing. Take down every plaque, save and restart the Keep with the designer offline. Verify that the retained body has the same design and that an authorised copy neither uses nor replaces it. |
| A lost or refused save cannot give someone else the right to publish. | Interrupt the write after the body arrives and before the record commits. Reconnect as a person without the maker's permission, then as its maker. Check that retries cannot generate a second original or acquire a right the failed transaction never recorded. |
| Independent worlds retain their own rules. | Share a permitted copy, close the line, and restart both sides. Use local materials and verify the destination uses its own costs. Respect each host's admission and ownership rules. Check the shared export and private backup separately. |

The current capture pass records the attach generation, drawing hash and mint
information. It can miss events under load. The world-wide maker credit table
holds no permission to keep or adapt a drawing. The plaque store follows its
bindings and may forget a body after the last reference is removed. Each can
supply context to a future Library. The tests above require evidence that the
server retains specifically for that use.

## Playable route now

Use [Study](plan-study.md) with two complete Plans the player already holds.
Then leave the Site Board's bridge job open and privately compare the footbridge
with the sheltered landing. Let the player decide how much of each drawing
belongs here. Save the result and send the original builder away. On the next
visit, check whether someone else can understand the choice from the route and
the building itself.
