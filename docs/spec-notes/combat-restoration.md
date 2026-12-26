# Combat restoration in this fork

[design] These notes describe the choices in this fork. For the upstream treatment of movement and combat, see [Actors, section 8.13](actors.md), [Combat rules, section 10](combat-rules.md) and [Animation, sections 3 and 4](animation.md).

## Player movement

[design] When a grounded power attack starts, keep the direction that combat selected. Let the attack animation move the player through the swing, including short steps and frames with no travel. Keep turning, collision and knockback. Release control when the swing ends or the attack layer disappears. This also applies to a standing attack if the player presses a movement key after starting it.

[design] Use the weapon's custom power animation on the forward input. Keep the standing group for a neutral attack. Record the direction and any perk move separately. The animation filename alone can be ambiguous.

[hypothesis] The exact point at which walking resumes in the original game needs a frame comparison for each direction. The standing and forward cases deserve separate checks. Compare both camera views, reverse the input halfway through the swing and repeat with an ordinary attack as a control.

## Creature attacks

[design] Use the attack that the engine selected after resolving animation replacements. A creature can close the gap during a lunge. Starting the lunge early should never extend its damage reach. Check contact when the hit comes due. A miss should stay a miss even if the player steps back into reach later.

[design] For a built-in ranged weapon, use the first usable Hit, Fire or Release marker relative to the start of the clip. Start the animation before consuming a round. Check the target and firing conditions again when playback reaches the marker. If the animation disappears after binding, cancel the pending shot. A missing clip at the outset or a missing cue leaves immediate firing available. See [attack_anims.rs](../../engine/nvforever/src/attack_anims.rs) and [npc_combat.rs](../../engine/nvforever/src/npc_combat.rs).

[design] A continuous burst has one windup. Later rounds use the weapon's cadence. For a handheld throw, prefer Release, fall back to Hit, then use the midpoint if neither is present. Scale the cue to the playback duration. Let the throw finish before changing to a fallback weapon.

[design] The Centaur draws its ranged weapon at 500 units and puts it away below 420. The Lakelurk uses 710 and 660. Between the two distances the creature keeps its current choice. These are estimates for the fork. See [body_weapons.rs](../../engine/nvforever/src/body_weapons.rs).

[hypothesis] The original game may use additional conditions when deciding between ranged and melee attacks. Compare at several distances while approaching and retreating. Record the weapon in hand before each trial.

## Co-op

[design] The host resolves damage. A guest plays the attack and follows confirmed shots for effects. The optional [network features](../../engine/nvf-coop/features) carry player power moves, creature swings, recoil and ranged variants. Match a ranged tag against locally installed animations using the normalized path. Two replacement folders can contain a file with the same name. Use local selection if no match exists. Playback age lets a guest resume a burst without replaying its windup.

[design] To check synchronization, compare clip paths and cue order on the two machines. Count damage events separately from flashes because the effect rate is limited. Test a delayed connection, join partway through a numbered attack cycle and interrupt the next attack before release. A timing check should compare the clip clock when the weapon fires with its marker. Comparing the marker with health loss would include projectile travel.
