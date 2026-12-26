# Combat Restoration changes

## First public source snapshot

Based on [NVForever commit c6c940257](https://github.com/LootJunkieAzza/NVForever/commit/c6c940257584fc10423947ce61109381b4ba28c1). The nightly date identifies the engine base. This fork has its own changes and test results.

### Player attacks

- Grounded power attacks use the animation's movement, including short steps. You can still turn, and ordinary swings keep their usual movement.
- A weapon's custom power attack plays on the forward input. Standing power attacks keep their own animation.
- Co-op players can see perk moves such as Legion Assault, even when the animation name doesn't say which direction the player chose.

### Creatures

- Melee attacks use the selected clip for movement and contact timing. Creatures can pursue a moving target before committing to a strike.
- Lakelurks and Centaurs switch between close attacks and ranged weapons. A small gap between the switch distances helps them avoid changing their minds every frame.
- A built-in ranged weapon waits for its animation cue before the first shot. Sustained fire follows the weapon's cadence. The Robobrain can use its secondary attack after losing its primary weapon.
- Ghost People finish a throw before drawing a fallback weapon. Spear release follows the throw animation.
- Animation scripts can query a creature's current attack. Co-op peers can select the same installed variant when different folders contain files with the same name.

### What I tested

Windows playtests covered the Super Sledge on both the stock nightly and the fork, plus Legion Assault in both camera views. Across two builds, 21 solo creature scenarios and 12 local co-op sessions included a simulated delay and several Enhanced Creatures encounters.

The clients matched 172 creature animation starts in order and 121 guest damage events. Across 267 measured first shots and burst starts, none fired before its cue. The longest delay was about 46 ms of animation time. These numbers measure when a shot left the creature. A projectile still has to reach its target.

The final rebuild added names for the co-op features. Its four guest retests account for 56 of those animation starts and 39 of the damage events. The host used a separate test build to start local sessions. Two earlier setups spawned the creature before the guest was ready and were excluded.

### Known limits

- The first minigun test skipped some intermediate network updates. The retest matched all ten burst starts. Rapid effects can still be grouped on the guest.
- A missing attack clip or unusable cue can leave a weapon firing immediately. Different mod versions can put different animation data at the same path.
- The tests covered local co-op. Internet sessions, every animation mod and every creature variant remain unverified.
- The focused melee and network suites passed all 152 tests. The full upstream test suite hasn't been run for this snapshot.
