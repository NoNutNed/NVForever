# NVForever Combat Restoration

An unofficial fork of [NVForever](https://github.com/LootJunkieAzza/NVForever) that brings player movement and creature attacks closer to *Fallout: New Vegas*.

Try a sideways power attack and hold the opposite direction halfway through. The swing carries you through the step, and you can still turn. With a Super Sledge, standing still gives you the regular power attack. Move forward to use the weapon's custom swing.

## Creature combat

Turn on **Settings → Gameplay → Combat → Creature melee restoration**. This setting also controls when creatures fire their built-in weapons. Player melee changes work independently of this setting.

- A ghoul can follow you as it closes the distance, then commit to its swing. The game checks for contact when the animation reaches the hit marker.
- A Lakelurk winds up before it fires. If it dies during the windup, the shot never leaves. The same timing code handles other built-in weapons, including a Sentry Bot's minigun.
- Ghost People release a throwing spear when the animation reaches the throw cue. If it was their last spear, they finish the throw before drawing another weapon.

The engine reads the animation that actually plays. That matters with [Enhanced Creatures](https://www.nexusmods.com/newvegas/mods/92824), where Centaur attacks with the same filename can have different release times. The playtests covered several encounters with version 1.11a. The mod is optional.

## Getting started

This branch contains source code. Official NVForever downloads follow upstream and don't include these changes. You'll need your own installation of *Fallout: New Vegas*. Keep the engine outside the game folder.

### Building on Windows

Install [Git](https://git-scm.com/), [Rust](https://rustup.rs/) with the MSVC toolchain, the Visual Studio C++ build tools and Python 3.11 or newer. Run these commands in PowerShell.

```powershell
git clone --branch combat-restoration https://github.com/NoNutNed/NVForever.git
Set-Location NVForever
Push-Location engine
cargo quick --locked -p nvforever --bin nvforever
Pop-Location
```

To try it with a separate profile, run these commands from the repository root. Enter the path to the game's Data folder when prompted.

```powershell
$env:NVFOREVER_DATA = Read-Host 'Fallout New Vegas Data folder'
$env:NVFOREVER_HOME = Join-Path $env:LOCALAPPDATA 'NVForever-Combat-Playtest'
$env:NVFOREVER_CREATURE_MELEE = '1'
$env:NVF_REPORTS = '0'
.\engine\target\release-quick\nvforever.exe --esm-schema schemas/fnv --nif-schema schemas/nif
```

The executable path assumes Cargo's default target directory. See the [build guide](docs/development.md) for other setups.

### Using an existing save

Back up your profile first. Copy the saves you want to try into the new profile's `saves` folder. Keep the original mod list and load order, and use a fresh manual save slot. The playtest build loaded older saves and reloaded new ones. Going back to an older engine with a new save is untested.

### Playing co-op

Use the same build and animation files on both computers. The host decides when a hit lands. The guest uses the host's choice of attack to play the matching animation. Rapid minigun fire can produce fewer visible flashes on the guest than rounds fired on the host.

## Branches and feedback

| Branch | Purpose |
| --- | --- |
| `combat-restoration` | The playtest version described here, based on [nightly-20261225.1](https://github.com/LootJunkieAzza/NVForever-Nightly/releases/tag/nightly-20261225.1) |
| `main` | Unmodified upstream code |
| `development` | Work in progress, initially identical to the playtest branch |

If you report a difference, mention the weapon or creature, the direction you moved, the camera view and any animation replacers. For co-op, say which player saw the problem. Please leave game files and saves out of reports.

[Changes and test results](CHANGELOG.md) · [Combat implementation notes](docs/spec-notes/combat-restoration.md) · [Original NVForever README](README.upstream.md)

## Credits and license

LootJunkieAzza and the NVForever contributors built the engine. This fork adds combat changes developed with help from OpenAI Codex. It has no official affiliation with the upstream project or the game's publishers. See the [license](LICENSE), [legal notes](LEGAL.md) and [contribution guide](CONTRIBUTING.md).
