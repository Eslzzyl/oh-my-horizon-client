# Oh My Horizon Client

A client-side utility mod for Horizon, implemented as a Wasm mod against the official Horizon SDK.

The mod runs on the client only. The server does not need to install it.

## Features

Feature design draws on OMMC, with selected features ported from Tweakeroo and other client-side utility mods.

### Mining and interaction

- Protect selected blocks from instant and held mining.
- Flat digging. Blocks below the player's foot level are protected, while sneaking allows digging below that plane.
- Prevent bed use in dimensions where beds explode.
- Prevent respawn-anchor interaction in dimensions where anchors are disabled, including empty-anchor interaction and glowstone charging.
- Prevent water-bucket use in dimensions where water evaporates, including waterlogging attempts.
- Protect scaffolding from mining. Empty hand and scaffolding are allowed by default; the allowed main-hand items are configurable.

### Free camera and rapid clicking

- Fly an independent camera through blocks with your configured movement, jump, sneak and sprint controls. The player model stays visible; player movement, mouse turning and interactions are blocked while the camera is detached.
- Configure camera speed from 0.05 to 8 blocks per tick, default 1. Sprint triples the speed; diagonal flight is normalized. The view uses chunks already loaded around the player. Gravity and damage still affect the player.
- Disabling free camera restores the original first- or third-person perspective. Dimension changes, respawn and disconnect disable it automatically. Menus, focus loss and pause stop camera movement.
- Fast left click and fast right click have independent toggles and counts from 1 to 64 clicks per client tick, default 2. At the usual 20 ticks per second, the default requests 40 clicks per second while the corresponding control is held.
- Rapid clicks follow normal attack/use processing, including mining and interaction protections, attack cooldowns and item cooldowns. Releasing the control stops synthetic clicks immediately. Menus, focus loss and free camera suspend rapid clicking.

### Rendering controls

- Disable mining crumbs and block-break bursts for built-in blocks while keeping hit and break sounds. Other mods' dynamically declared blocks require their own block-part attachment in the pinned SDK.
- Hide creature and player models during the death animation. Drops, experience and entity cleanup continue normally. The game's living-entity shadows and burning effects remain; the ender dragon uses a separate renderer.
- Hide falling-block entities such as sand, gravel and anvils, including their shadows and outlines. Physics, damage and eventual block placement continue normally.
- Disable all particles by blocking new ordinary particles and clearing the particle engine every frame, including existing particles, emitters, vibration signals, pickup animations and mod-controlled particles. This also applies while menus or pause are active. Turning this off permits new particles; cleared particles stay cleared.
- Each control is independent and disabled by default. The all-particles control also suppresses block debris; disabling it preserves the separate block-debris choice.

### Equipment and entity highlighting

- Automatically switch between Elytra and chestplate. While airborne, outside water, not levitating, and not gliding, the first Elytra in the player inventory is equipped. The first chestplate is equipped when gliding ends.
- Highlight entities with colored outlines. The filter supports allowlist, denylist, all entities, custom-name matching, and a configurable RGB color.
- Searchable block and entity list editors with localized names, canonical IDs, manual entries, wildcard patterns, duplicate detection, and existing-entry markers.

### Coordinate waypoints

- Create a waypoint with `/highlightWaypoint <x> <y> <z>`.
- Clear the current waypoint with `/highlightWaypoint clear`.
- Display a red target through terrain and show its coordinates and distance while aiming at it.
- Select the same coordinate again to display a red beam for 10 seconds.
- Convert X and Z by 8 when moving between the Overworld and the Nether. Clear the waypoint when changing to another dimension or disconnecting.
- Parse integer coordinates from chat, including forms such as `[x:1, z:3]`. Missing Y defaults to `64`.
- Add local waypoint actions to coordinate text while preserving existing text styling and click actions unless forced parsing is enabled.
- Send the block under the crosshair as `[x, y, z]` through the normal chat send path.

Some planned features are not included because of limitations in the current Horizon SDK.

### Automatic fishing

Enable automatic fishing and cast a fishing rod manually to start. The mod reels in when the float reports a bite, then casts again after the configured delay (default 1 second, adjustable from 0 to 10 seconds). The main hand must hold a fishing rod. Switching items, opening a screen, losing focus, or enabling free camera stops the current cycle; cast manually to start again. The server must synchronize the float's bite state.

## Configuration

Open **Options → Mods → Oh My Horizon Client** to configure the mod. The interface provides English and Simplified Chinese translations.

Waypoint display and chat-coordinate parsing are enabled by default. Automatic fishing, mining protection, flat digging, explosion protection, water-bucket protection, automatic Elytra switching, entity highlighting, scaffolding protection, forced chat parsing, free camera, fast left click, fast right click, and all rendering controls are disabled by default.

The default protected-block list is:

- `minecraft:budding_amethyst`
- `_bud`

The default entity allowlist contains `minecraft:wandering_trader`.

Protected-block entries match case-sensitive IDs or localized-name substrings. Entity entries match complete IDs. Both list types support `*` and `?` wildcard patterns; an entity ID without a namespace uses `minecraft:`. Each list holds up to 64 entries.

## Hotkeys

| Default | Action |
| --- | --- |
| `O+C` | Open the mod configuration |
| `O+I` | Capture the block or entity type under the crosshair and choose a destination list |
| `O+P` | Send the coordinates of the block under the crosshair |
| `C` | Clear the current waypoint |

Open the hotkey editor from the mod configuration page or from **Options → Controls → Key Binds → OMHC Hotkeys**.

Click a binding button, press the desired keys in order, and press `Escape` to finish recording. To record a mouse button, click the binding button with that mouse button while it is selected for recording. Pressing `Escape` before recording any input unbinds the action. Every row has a Reset button. The Feature Hotkeys page provides bindings for supported feature toggles, including automatic fishing, free camera, fast left click, fast right click and the four rendering controls, and starts with those bindings unassigned.

Chords match the recorded order and do not trigger while extra keys are held. Hotkeys are inactive while a screen is open or the window is unfocused. Existing shortcut values are migrated automatically when the new storage is first used.

## Installation

1. Obtain `oh_my_horizon_client.hmod`.
2. Add the file to the Horizon client's mod collection.
3. Start the game and configure the mod under **Options → Mods → Oh My Horizon Client**.

The build output is `target/horizon-mod/oh_my_horizon_client.hmod`.

## Building

The project expects a Horizon source checkout beside this directory and uses Rust `1.99.1`.

```sh
export PATH="$PWD/../horizon/target/debug:$PATH"
export RUSTUP_TOOLCHAIN=1.99.1
cargo horizon-mod check
cargo test --lib
cargo horizon-mod build --wasm
```

Install the toolchain with the required source and Wasm target components if needed:

```sh
rustup toolchain install 1.99.1 \
  --component rust-src \
  --target wasm32-unknown-unknown
```

The project uses Horizon SDK commit `b7fad5b4222906033b3a3621924169e9256b1eee`. The official CLI prepares it under `.horizon/sdk/`. For Wasm registration, `src/features/vanilla_blocks_26_4_1.txt` contains the Minecraft 26.4.1 built-in block IDs from `registries.json`; update it when changing the target game version.

## Releases

The GitHub Actions workflow watches pushes to `main` and compares the version in `horizon-mod.toml` with the latest GitHub Release. It runs the full Wasm build only when the version is new, then creates the matching `v<version>` tag and uploads the `.hmod` package and its SHA-256 file.

The current version is `0.1.0`. After the workflow is pushed, the first push to `main` publishes `v0.1.0` automatically. Future releases require only a version update in `horizon-mod.toml` and a push to `main`.

## Project metadata

- ID: `oh_my_horizon_client`
- Type: client-side Wasm mod
- API: `0.2`
- Version: `0.1.0`
- UI languages: English and Simplified Chinese
