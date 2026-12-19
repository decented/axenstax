//! Short spoken introductions and Steps tips for touch. These are authored by
//! Trial token so a changed desktop binding or a translated name cannot alter
//! the meaning of a gesture. The numbered objectives are shared by all inputs.

/// A short landscape display can miss the entire build beside spawn.
/// Only aim at a nearby block the arena actually supplies, once on entry.
pub(crate) fn face_touch_focus(arena: &super::ArenaSetup, seat: &mut crate::player_slot::PlayerSlot) {
    let Some(at) = arena.touch_focus else { return };
    if !at.iter().all(|n| (-32..=32).contains(n)) || !arena.blocks.iter().any(|b| b.at == at) {
        return;
    }
    let target = seat.player.pos.floor() + glam::IVec3::from_array(at).as_vec3() + glam::Vec3::splat(0.5);
    let d = target - seat.player.eye_pos();
    if d.x.hypot(d.z) < 0.01 {
        return;
    }
    seat.camera.yaw = (-d.x).atan2(-d.z);
    seat.camera.pitch = d.y.atan2(d.x.hypot(d.z));
}

/// Challenges use their bundled token. Ghost races use their race id.
pub(crate) fn trial_satoshi_touch(token: &str) -> (&'static str, &'static str) {
    match token {
        "onboarding" => (
            "Welcome, friend. Move with the stick and drag to look around. Aim at the hill and hold Break. Tap Steps to see what comes next.",
            "Hold Break to dig. Open Inventory to craft. Tap Place to build. At the fire, use Place with planks, flint and steel, then raw food. When cooked, tap Place with an empty hand.",
        ),
        "mine" => (
            "See the stone ahead? Let’s see where a tunnel takes you.",
            "Tap the pickaxe in your hotbar. Aim at the stone and hold Break until the block comes loose.",
        ),
        "craft" => (
            "That oak has all the wood you need for your first workbench.",
            "Hold Break on the logs. Open Inventory to make planks. Tap Place to set down your crafting table, then aim at it and tap Place to use it.",
        ),
        "smelt" => (
            "Let’s turn that raw iron into a tool. The furnace does the hot work.",
            "Tap Place to set down the furnace, then tap Place again to open it. Put coal below the raw iron. Take out the ingots and use the crafting table.",
        ),
        "cook-three" => (
            "What’s for supper? You could cook a few meals here or see what’s biting in the pond.",
            "Hold Break to gather planks by the pond. At the campfire tap Place with planks, flint and steel, then raw food. Use Place with an empty hand to collect your meal.",
        ),
        "build" => (
            "There’s a floor ready for you. Where should the window go for the best view?",
            "Tap a hotbar slot, aim at a block face and tap Place. Leave room for the door and glass. Double-tap Jump to fly or land.",
        ),
        "power" => (
            "Can you light the lamp from across the room?",
            "Tap Place to lay a continuous line of cable between the lever and the lamp. Aim at the lever and tap Place to flip it.",
        ),
        "logic-gate" => (
            "Imagine a lamp that lights up when you walk in. Let’s make one.",
            "Tap Place to connect the sensor to the gate and the gate to the lamp with cable. Walk in front of the sensor.",
        ),
        "piston" => (
            "A doorway hidden in the wall! Let’s give it a moving part.",
            "Face the sticky piston towards the block you want to move. Connect the lever with cable, then aim at the lever and tap Place.",
        ),
        "rail-rider" => (
            "Lay the railway up to the purple block, then take its first ride.",
            "Tap Place to lay connected rails onto the purple block. Select the cart and tap Place on a rail. Choose an empty slot, aim at the cart and tap Place to climb in.",
        ),
        "bucket" => (
            "There’s a dry trough waiting for water. Or would you like to build your own pool?",
            "Select the bucket. Aim at the pond and tap Place to fill it. Aim inside the trough or pool and tap Place to pour.",
        ),
        "harvest" => (
            "A little soil and a few seeds can grow a whole golden row.",
            "Aim at dirt and tap Place with the hoe, then with seeds. Use Place with bone meal to help them grow. Hold Break on ripe wheat.",
        ),
        "farmhand" => (
            "The sheep could use a trim. Shall we collect some milk too?",
            "Walk up close and tap Place with shears for the sheep or an empty bucket for the cow.",
        ),
        "rancher" => (
            "Two cows can have a calf. What happens if you pair a horse with a donkey?",
            "Select wheat. Aim at one animal and tap Place, then do the same for its partner. Look for hearts over both.",
        ),
        "tame-wolf" => (
            "Who would you like for a companion? Each animal has a favourite snack.",
            "Choose bones for the wolf, fish for the cat, seeds for the parrot or berries for the fox. Move close and tap Place to offer food.",
        ),
        "fish" => (
            "Find a spot on the dock and keep an eye on the water.",
            "Select the rod. Aim at the pond and tap Place to cast. Tap Place again as soon as the float dips and splashes.",
        ),
        "ride" => (
            "The horse and the Nostrich are both ready for a ride. Can you reach the far post?",
            "Choose an empty slot, walk up close and aim at the animal. Tap Place to climb aboard. Use the stick to steer onto the purple patch by the lantern post.",
        ),
        "vendor-sale" => (
            "The stall has bread and you have spare stone. Fancy a swap?",
            "Walk up to the wooden stall, aim at it and tap Place. Choose the trade for bread.",
        ),
        "claim-plot" => (
            "Which corner will mark the start of your new home?",
            "Select the plot marker, aim at open ground and tap Place. Choose the sign and tap Place beside the marker.",
        ),
        "scavenger" => (
            "Three minutes and an empty bag. How many different things can you find?",
            "Hold Break to gather a little of each material. Open Inventory and turn logs into planks, then sticks. Each new kind counts once.",
        ),
        "lava-floor" => (
            "The floor is lava! Can you make a path of stepping stones to the purple block?",
            "Aim at the edge of a block and tap Place to extend the path. Use the stick to move, and tap Jump to cross a gap and climb onto the purple block.",
        ),
        "funny-farm" => (
            "A whole farm to look after. Who needs you first?",
            "Choose a bone for the wolf, wheat for both cows, an empty slot for the horse or shears for the sheep. Aim close and tap Place.",
        ),
        "generator" => (
            "Will you catch the wind, harness the current or turn the crank yourself?",
            "Tap Place to set up a wheel in the current, a wind turbine on the platform or a hand crank. Run cable from your choice to the lamp.",
        ),
        "obsidian" => (
            "Where lava meets water, a shiny black block can form. Give it a moment.",
            "From the edge of the pad, tap Place with the lava bucket. Pour water beside it with Place. Hold Break on the obsidian.",
        ),
        "dye" => (
            "There are three more colours hiding in your red, yellow and blue dyes.",
            "Aim at the crafting table and tap Place to open it. Put two different dyes side by side. Take the result and try the other pairs.",
        ),
        "copper-rush" => (
            "Those orange flecks in the stone are the start of your first cable.",
            "Hold Break with the stone pickaxe. Tap Place to open the furnace. Put ore above coal. At the table put a copper ingot between two pieces of rubber.",
        ),
        "follow-the-plan" => (
            "Someone left you a Plan. Let’s turn that glowing outline into a hut, one block at a time.",
            "Select the Plan, aim at flat ground and tap Place. Choose Place in world. Use Turn to rotate, then tap Build and choose Guide me. Select planks or glass and tap Place to fill each glowing space. Tap Steps for materials.",
        ),
        "fresh-coat" => (
            "Try a new colour on your mannequin. Pin saves your look and puts it on.",
            "Tap Hide. Select the Bellows and aim at the mannequin. Hold Pump until it stays big. Tap an empty slot, then Paint. Pick a colour and close. Aim at the body and tap Dab. Open Paint again and tap Pin.",
        ),
        "bouncer" => (
            "Can you make a block creature bounce? Choose a block on the hotbar, then open Rig Studio in Steps.",
            "Select a block on the hotbar. In Steps, tap Rig Studio. Tap a part like Head, choose Bounce, then tap Spawn.",
        ),
        "stand-back" => (
            "You don't always have to lay every block. Set the Plan down, step back, and let it raise itself.",
            "Select the Plan, aim at flat ground and tap Place. Choose Place in world, then tap Build and choose Build it automatically. Then wait.",
        ),
        "mill-yard" => (
            "A mill that works while you watch. Give it power and a grove, and it turns a tree into planks all by itself.",
            "Select the Sawmill, aim at the top of the hopper and tap Place. Put the lever on the post beside it, aim at the lever and tap Place. Wait.",
        ),
        "stone-mill" => (
            "Rock that makes more rock! Sit a mill on the bare stone, give it a chest and some power, and count.",
            "Select the Stone Mill, aim at the bare stone and tap Place. Place the chest on top of it and the lever beside it, then tap Place on the lever.",
        ),
        "bloomery" => (
            "A Bloomery is a furnace that minds itself. Fuel above, a chest below, a Stone Mill near, and out comes iron.",
            "Place the Stone Mill on the bare stone, then the Bloomery on the hopper. Put a chest on top, tap Place on it and add the coal. Switch on the lever.",
        ),
        "wind-turbine" => (
            "Down here the trees swallow the wind. Up there it never stops. Get your wind turbine above the leaves.",
            "Double-tap Jump to fly. Place the wind turbine on top of the leaves with open sky above, then lay cable down to the lamp with Place.",
        ),
        "sprint" => (
            "Sixty blocks to the bright beacon. See if you can keep it straight ahead.",
            "Drag to face the beacon. Push the stick forwards to the edge of the ring to sprint.",
        ),
        "cross-country" => (
            "Where would you run to keep the beacon in sight and avoid the steepest hills?",
            "Push the stick to the edge to sprint. Drag to steer around hills and tap Jump for small gaps.",
        ),
        "marathon" => (
            "It’s a long way to the beacon. Pick a line you can follow for a while.",
            "Push the stick forwards to the edge to sprint. Drag to turn gently around obstacles and keep the beacon in sight.",
        ),
        "kill" | "armour-up" | "breach-and-clear" | "champion" => (
            "Tap Steps to see the Trial objectives.",
            "Tap Pause, then Controls to review the touch buttons.",
        ),
        "hook-and-swing" => (
            "See that beam high over the tower? Hook it, reel yourself up and land on the purple top.",
            "Aim at the beam and tap the hook button. Hold Jump to reel in, then tap the hook button again over the purple top to let go.",
        ),
        "up-and-away" => (
            "A blimp full of gas and a tower on the skyline. Fly up and land on the purple pad on top!",
            "Choose an empty slot, aim at the blimp and tap Place to climb in. Steer with the stick, hold Jump to rise and Sneak to sink onto the pad.",
        ),
        // The Grey Quarry's story has no input prompts. Keep its authored lines.
        _ => super::trial_satoshi(token),
    }
}

/// Only an exact bundled challenge name gets a tip. The active race carries
/// its own id, so community scenarios never gain a tip by sharing a race title.
pub(crate) fn trial_satoshi_touch_for_display(display: &str) -> (&'static str, &'static str) {
    super::challenge_text(display).map_or(("", ""), |entry| trial_satoshi_touch(entry.token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario;

    #[test]
    fn the_first_dig_faces_the_authored_block_only_when_requested() {
        for (token, name, at) in [("mine", "stone", [3, 1, 0]), ("onboarding", "grass", [3, 0, -1])] {
            let mut def = scenario::named_builtin_def(token).unwrap();
            let spawn = glam::vec3(-3.5, 75.0, 8.5);
            let mut seat = crate::player_slot::PlayerSlot::new(0, spawn, 4.0 / 3.0);
            let arena = def.arena.as_mut().unwrap();
            face_touch_focus(arena, &mut seat);
            let cell = arena.blocks.iter()
                .find(|b| b.at == at && b.block == name).unwrap();
            let target = spawn.floor() + glam::IVec3::from_array(cell.at).as_vec3() + glam::Vec3::splat(0.5);
            let aim = (target - seat.player.eye_pos()).normalize();
            assert!(seat.camera.forward().dot(aim) > 0.999);
            assert_eq!(seat.player.pos, spawn);
            for focus in [None, Some([1, 18, 0]), Some([i32::MIN, 1, 0])] {
                arena.touch_focus = focus;
                seat.camera.yaw = 0.3;
                seat.camera.pitch = 0.4;
                face_touch_focus(arena, &mut seat);
                assert_eq!((seat.camera.yaw, seat.camera.pitch), (0.3, 0.4));
            }
        }
    }

    fn check_touch_text(token: &str, text: &str) {
        let desktop = [
            "mouse", "click", "clicking", "key", "keys", "wasd", "shift", "ctrl", "tab",
            "spacebar", "press", "esc", "e", "h", "r", "y", "keyboard",
        ];
        let hits = crate::copy_lint::banned_in(text, &desktop);
        assert!(
            hits.is_empty(),
            "{token} has desktop prompts {hits:?} in {text:?}"
        );
    }

    #[test]
    fn bundled_challenges_share_tasks_and_resolve_both_sets_of_spoken_lines() {
        for (token, display) in scenario::challenge_listing() {
            let def = scenario::named_builtin_def(token).unwrap();
            let (intro, tip) = trial_satoshi_touch(token);
            assert!(!intro.is_empty() && !tip.is_empty(), "{token}");
            assert_eq!(trial_satoshi_touch_for_display(&display), (intro, tip));
            let (i, h) = scenario::trial_satoshi(token);
            assert_eq!(scenario::trial_satoshi_for_display(&display), (i, h));
            let end = scenario::trial_satoshi_end(token);
            assert_eq!(
                scenario::trial_satoshi_lines_for_display(&display),
                (i, h, end)
            );
            assert_eq!(
                scenario::challenge_help_for_display(&display),
                scenario::challenge_help(token)
            );
            assert_eq!(
                scenario::trial_recipe_hints_for_display(&display),
                scenario::trial_recipe_hints(token)
            );

            let expected = scenario::objective_tasks(&def, scenario::trial_task_labels(token));
            let mut tasks = scenario::trial_tasks_for_display(&display).unwrap();
            assert_eq!(tasks, expected, "{token}");
            // These are the shared fields in the gallery and How it works.
            for text in [
                display.as_str(),
                intro,
                tip,
                end,
                scenario::challenge_help(token).0,
            ] {
                check_touch_text(token, text);
            }
            if let Some(unlock) = &def.unlock {
                check_touch_text(token, &unlock.hint);
            }
            for line in &tasks.lines {
                check_touch_text(token, line);
            }
            for route in &tasks.routes {
                check_touch_text(token, &route.name);
            }
            tasks.lines.clear();
            assert_eq!(scenario::trial_tasks_for_display(&display), Some(expected));
        }
    }

    #[test]
    fn races_explain_the_stick_and_keep_the_gallery_text_free_of_keys() {
        for race in crate::trials::CATALOG {
            let (intro, tip) = trial_satoshi_touch(race.id);
            assert!(!intro.is_empty() && tip.contains("stick") && tip.contains("sprint"));
            for text in [race.name, race.blurb, intro, tip] {
                check_touch_text(race.id, text);
            }
        }
    }

    #[test]
    fn first_light_the_plan_and_the_editors_name_the_actual_buttons() {
        let first = scenario::named_builtin_def("onboarding").unwrap();
        let (_, hint) = trial_satoshi_touch_for_display(&first.display_name);
        assert_ne!(
            hint,
            scenario::trial_satoshi_for_display(&first.display_name).1
        );
        for instruction in ["Hold Break", "Inventory", "Place", "empty hand"] {
            assert!(
                hint.contains(instruction),
                "missing {instruction} from {hint}"
            );
        }
        let (_, plan) = trial_satoshi_touch("follow-the-plan");
        for action in ["tap Place", "Place in world", "Turn", "Build", "Guide me", "planks or glass", "Steps"] {
            assert!(plan.contains(action), "missing {action} from {plan}");
        }
        let (_, paint) = trial_satoshi_touch("fresh-coat");
        for action in ["Bellows", "Pump", "empty slot", "Paint", "Dab", "Pin"] {
            assert!(paint.contains(action), "missing {action} from {paint}");
        }
        let (intro, hint) = trial_satoshi_touch("bouncer");
        for action in ["hotbar", "Steps", "Rig Studio"] {
            assert!(intro.contains(action) && hint.contains(action), "{action}");
        }
        for action in ["Head", "Bounce", "Spawn"] {
            assert!(hint.contains(action), "missing {action} from {hint}");
        }
    }

    #[test]
    fn rail_rider_switches_to_an_empty_slot_before_boarding() {
        use crate::hands::Hand;
        use crate::item::MaterialId;

        let rail = scenario::named_builtin_def("rail-rider").unwrap();
        let mut seat = crate::player_slot::PlayerSlot::new(0, glam::Vec3::ZERO, 4.0 / 3.0);
        scenario::provision_all_players(std::slice::from_mut(&mut seat), &rail);
        seat.hotbar_slot = 1;
        assert!(seat.consume_one_material_for(Hand::Main, MaterialId::WoodCart));
        assert!(seat.held_for_use(Hand::Main).is_some(), "the spare cart would dispatch freight");
        seat.hotbar_slot = 2;
        assert!(seat.held_for_use(Hand::Main).is_none());

        let (_, hint) = trial_satoshi_touch_for_display(&rail.display_name);
        assert!(hint.contains("tap Place on a rail. Choose an empty slot"), "{hint}");
        assert!(hint.contains("tap Place to climb in"), "{hint}");
    }

    #[test]
    fn unrelated_scenarios_do_not_inherit_bundled_instructions() {
        assert_eq!(trial_satoshi_touch("community"), ("", ""));
        for display in ["First Light", "onboarding", "Community Trial"] {
            assert_eq!(trial_satoshi_touch_for_display(display), ("", ""));
            assert_eq!(
                scenario::trial_satoshi_lines_for_display(display),
                ("", "", "")
            );
            assert_eq!(scenario::challenge_help_for_display(display), ("", ""));
            assert!(scenario::trial_recipe_hints_for_display(display).is_empty());
            assert!(scenario::trial_tasks_for_display(display).is_none());
        }
    }
}
