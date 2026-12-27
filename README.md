<div align="center">

<img src="docs/assets/logo.png" alt="TesselGG logo: a winking cat on a playing card" width="180" />

# TesselGG

**A game launcher for playing together on the same PC.**

One library for all your games. A seat, a controller and a piece of the screen for each player.

![Status: in development](https://img.shields.io/badge/status-in%20development-d92c54?style=flat-square&labelColor=1c182b)
![Platform: Windows](https://img.shields.io/badge/platform-Windows-3e78c9?style=flat-square&labelColor=1c182b)
[![Written in Rust](https://img.shields.io/badge/written%20in-Rust-f2b632?style=flat-square&labelColor=1c182b&logo=rust&logoColor=white)](Cargo.toml)
![Languages: English and Spanish](https://img.shields.io/badge/app-English%20%2B%20Espa%C3%B1ol-6b5f9e?style=flat-square&labelColor=1c182b)

<sub>**English** · [Español](docs/readme/README_es.md)</sub>

<p>
  <a href="#preview">Preview</a> ·
  <a href="#in-development">What it does</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#try-it">Try it</a> ·
  <a href="#what-main-holds-today">What is in <code>main</code></a>
</p>

<img src="docs/assets/banner.png" alt="TesselGG: a cat holding a hand of cards with a golden one in the middle, and the slogan Your games. Your people." width="960" />

</div>

---

## Why TesselGG

Playing on the same couch should be easy. In practice you open several launchers, fight with controllers and move windows by hand.

TesselGG wants to put that in one place: pick a game, sit everyone down and play.

> [!NOTE]
> The app is in development and has no release yet. It lives in the [open pull requests](https://github.com/cyuxSz/tesselgg-public/pulls). The `main` branch holds only part of the source code.

## Preview

<div align="center">
  <img src="docs/assets/ui-board.png" alt="TesselGG board with a game picked, four seats and a split screen for four players" width="960" />
  <br />
  <sub>Real capture of the version in development: a game on the board, four seats and the screen split in four. The games are made up for the example.</sub>
</div>

## In development

This is what the version under review does today. It is not in `main` yet.

- **One library.** Finds your installed games from Steam, GOG, Epic and Battle.net, plus the folders you choose.
- **Split screen.** Opens one copy of the game per player and moves each window to its place, without its title bar. You arrange the screens by dragging, and Ctrl+Shift+F4 closes every copy. Some games do not allow more than one copy.
- **Controllers per seat.** Press a button to take a seat. Made for Xbox, PlayStation and Nintendo controllers.
- **Handlers.** A wizard helps you create a settings file for a game and choose the player count. You can review the changes before applying them and undo them later.
- **Mods.** See installed mods the app recognizes and turn them off or back on. Changes take effect the next time you open the game.
- **Shared game room.** Share the game window and its sound. Guests can watch or play with a controller or keyboard. If a connection is slow, the picture quality drops and comes back by itself. For guests to play, the host PC needs ViGEmBus.
- **Friends over the internet.** Add friends by code, see who's online and invite them to the room. On the same home network you can also join with a room code.
- **Make it yours.** Player profiles, a cat avatar for each player, and 14 visual themes that you can copy and edit.

<div align="center">
  <img src="docs/assets/ui-library.png" alt="Library with games from a folder and one collection per store" width="470" />
  <img src="docs/assets/ui-split.png" alt="Arranging four players on the screen" width="470" />
  <img src="docs/assets/ui-handlers.png" alt="A handler showing every change before applying it" width="470" />
  <img src="docs/assets/ui-room.png" alt="A same-network room with two people in it" width="470" />
  <br />
  <sub>The library, the screen layout, a handler with its changes in view, and a room with two people. Real captures of the version in development.</sub>
</div>

**Still to test** are split screen with real games and physical controllers, and sound and controls when sharing a game between two PCs on different networks.

## How it works

<div align="center">
  <img src="docs/assets/four-seats.png" alt="Four cats with controllers, one screen split in four" width="960" />
</div>

```mermaid
flowchart LR
  A["Your stores and folders"] --> B["Library"]
  B --> C["Pick a game"]
  C --> D["Seat the players"]
  D --> E["Arrange the screens"]
  E --> F["One copy per player"]
```

TesselGG does not include, download or check games. You choose what to add, and you need the right to use it.

**Your data.** Profiles stay on your PC, in `%APPDATA%\TesselGG` on Windows. In portable mode they live in `TesselGG_Data`, next to the app; turn it on with a `tesselgg.portable` file or the `--portable` option. On Unix, profiles left in the temporary folder by older versions are copied once, if only your account could change them. On Windows the app tells you where they are. The originals are always kept.

**If it crashes.** The app writes what happened in the `fallos` folder, next to your profiles, and tells you the next time you open it. It keeps the last ten, takes out the folders of your PC and sends nothing. It does not look for new versions by itself either: Settings › About has a button that opens the releases page.

## Try it

There is no installer yet. To build the version in development on Windows you need Git, stable Rust, the MSVC Build Tools and CMake. Use a short folder path, because CMake can fail with very long ones.

```powershell
git clone https://github.com/cyuxSz/tesselgg-public C:\tesselgg
cd C:\tesselgg
git fetch origin pull/83/head
git switch --detach FETCH_HEAD
cargo run --release --locked
```

`cargo run` opens the new app (`tesselgg.exe`). To open the old one, use `cargo run -p tessel-cli --bin tesselgg-cli`.

The first build can take close to half an hour.

## What `main` holds today

A selection of the source code, to read. **It does not build**, because some modules and the app's entry point are not there yet.

| Folder | What is inside |
|---|---|
| `crates/tessel-core` | Player profiles, saves, game library and settings |
| `crates/tessel-handlers` | Reading handler files |
| `crates/tessel-input` | Controller profiles |
| `crates/tessel-net` | Friends and remote input |
| `crates/tessel-platform` | What each operating system can do |
| `crates/tessel-ui` | Interface pieces |
| `crates/tessel-web-guest` | A touch page for guests |
| `crates/tessel-win32-ffi` | Windows: screens, windows, sound and processes |
| `tools/release-checks` | Checks for publishing a version |

## License

TesselGG is free software, in three layers:

| Part | License |
|---|---|
| App and engine: everything not listed below | [GPL-3.0 or later](LICENSE) |
| `crates/tessel-handlers`, plus the sample themes, handlers and mods we publish | [MIT](crates/tessel-handlers/LICENSE-MIT) or [Apache-2.0](crates/tessel-handlers/LICENSE-APACHE), your choice |
| Name, logos and the cat in the logo | [Trademark rules](TRADEMARKS.md) |

You can use, change and share the app. If you share a changed version, you must offer its code under the same GPL and use another name and look. Anything released before this change keeps the license it came with.

The app includes the Chakra Petch typeface, under the [SIL OFL 1.1 license](crates/tessel-ui-gpui/assets/fonts/ChakraPetch-OFL.txt).

Want to help? Start with the [contributing guide](CONTRIBUTING.md).
