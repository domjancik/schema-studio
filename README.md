# Schéma Studio

Schéma Studio is the primary UI for Schéma on Windows and WebGPU. Studio starts in local capture mode. Desktop builds can send output directly. Connecting a remote node is a separate action.

## Build

Use Node.js 22 or newer, Rust 1.96.0 and wasm-bindgen-cli 0.2.129. Run these commands from the checkout.

```sh
node release/engine.mjs
rustup toolchain install 1.96.0 --profile minimal --target wasm32-unknown-unknown
cargo +1.96.0 build --locked --release --lib --target wasm32-unknown-unknown
cargo +1.96.0 install wasm-bindgen-cli --version 0.2.129 --locked
wasm-bindgen target/wasm32-unknown-unknown/release/atelier.wasm --target web --out-name studio --out-dir web
node serve.cjs
```

Open http://127.0.0.1:8751 in a browser with WebGPU. To build and test on Windows with the MSVC build tools installed, run these commands after the engine fetch.

```powershell
cargo +1.96.0 test --locked --release --lib
cargo +1.96.0 build --locked --release --bin atelier
Copy-Item target/release/atelier.exe Schema-Studio.exe
.\Schema-Studio.exe
```

The internal crate and existing browser storage keys retain the original identifier for compatibility. Saves in different browser origins are independent. Export a project before switching domains and reopen it at the destination.

## Opening the Director stack

Choose **Director** in the Stack header or above the fixture list. The clapperboard icon opens Director in narrow panels. The active target turns mint. Choose a fixture to return to its stack.

Using the header of a pinned Stack changes that pane alone. Selecting Director from Fixtures opens it in a Stack that follows selection. In Show, the Selection panel also offers Director when edits are unlocked.

## Choosing colors

Click a color value in the Inspector, a Block, or Show. Drag the hue strip, then drag right for saturation and up for brightness. The first swatch restores the original color. The second previews the draft. **Apply** or Enter sends the edit to the owning control. **Cancel** or Escape discards it. With Perform locked, Program color changes remain temporary until released.

Type any of these formats in the same field. The Hex, RGB and HSV buttons convert the current value for editing.

| Format | Example |
| --- | --- |
| Color name | `Deep Sky Blue`, `amber`, `mint` |
| Hex | `#0bf`, `#00bfff`, `#00bfff80` |
| RGB | `rgb(0, 191, 255)`, `0 191 255`, `rgb(0% 75% 100%)` |
| HSV | `hsv(195°, 100%, 100%)`, `hsv 195 100 100` |

Name matching ignores spaces and capitalization. Hex accepts an optional final alpha channel. Other edits preserve existing alpha. Saved colors use the engine's sRGB hex format.

## Compact keyboards

Backspace and Delete both remove the selected branch. Use **Shift+M → Remove Block** to remove just one Block where supported. **I** adds an input, **Shift+I** wraps the selection and **[** or **]** moves between panels. On Mac, use **Cmd+/** for help, **Cmd+[** and **Cmd+]** for navigation, **Cmd+Z** to undo and **Cmd+Shift+Z** to redo. **Cmd+,** opens shortcut settings. Use Ctrl in place of Cmd on Windows.

## Standalone desktop output

Open **Widgets → Transport** in the desktop application or choose **Set up output** in Show. No separate server or node is required. Disconnect any remote node before enabling local output.

1. Choose **Open DMX** and select an FTDI adapter and the universe patched to Main, or choose **Art-Net** and set the destination IP addresses and ports. USB sends one universe at up to 40 fps. Art-Net sends the patched universes of Main and named destinations at up to 44 fps.
2. Choose **Enable output…** and review the physical destinations and universes. **Start sending** opens the sender. This can immediately change the lights. The live frame count and rate indicate successful writes to the driver or network socket. They do not confirm fixture reception.
3. **Blackout** mutes the engine's lighting output while the sender continues running. **Pause** holds playback. **Stop output** in the editor, Transport or Show ends transmission. Studio attempts a final zero frame to each active destination. A disconnected device or unreachable receiver can retain its last state.

Output permission lasts only for the running session. Changing the patch or transport, replacing a project, reopening a session, a sender error or a one-second loss of fresh evaluated frames stops output. Recheck the destinations before enabling it again. Saving, reopening and undo never arm the sender. Channel tests and debug focus require output to be off. Browser builds, isolated capture sessions and development reload sessions do not open transports.

## Open DMX

Choose **Widgets → Transport → Open DMX**. The Windows app lists FTDI adapters through the D2XX driver. With a connected node, Studio requests that node’s inventory from `GET /api/output/devices`. Browser access depends on the node's origin policy. A standalone browser cannot enumerate local USB.

Select a device to set its serial in the local draft. **Refresh devices** keeps the saved choice even if disconnected. **Enter serial** works offline. An FTDI listing alone does not establish DMX compatibility. Inventory-only nodes cannot send Open DMX. Scanning and choosing a device leave hardware output off and do not reconfigure a node. Connect the adapter to the computer running the desktop application for standalone use.

## Engine

Develop Studio in this repository against [schema-rs main](https://github.com/domjancik/schema-rs/tree/main). For an engine extension under review, use a short-lived branch targeting main and switch back after merge.

| Command | Effect |
| --- | --- |
| `node release/engine.mjs` | Reproduce the checked-in engine revision and verify the source hashes. |
| `node release/engine.mjs check` | Test current engine main in an isolated directory without changing the lock or the working engine. |
| `node release/engine.mjs update` | Run the checks and update the working dependency and lock on success. |

Both development commands accept a branch name after the command. Use the Rust toolchain and WebAssembly target listed above. Each check resolves the branch once and runs Studio's native unit tests, desktop check and WebAssembly check against that commit. Review and commit [engine.lock.json](engine.lock.json) with the corresponding Studio changes. CI and release builds use the recorded commit. License notices for bundled dependencies are in assets.

Studio uses the engine’s `EngineSession` and `scenic::catalog()`. The `engine-local` adapter still applies guarded changes for live controls and map images at build time. The downloaded `headless/` directory is a dependency cache. Make engine changes upstream.

New fixtures derive their channel offset from the patch address. Existing explicit offsets remain in effect until you choose **Fixture setup → Use patch address**.

## Releases

Pushes to main build [Preview](https://schema-preview.domj.net). Only a pushed release tag of the form v1.2.3 on a commit reachable from main publishes [Stable](https://schema-studio.domj.net). Prerelease tags are ignored. Each site publishes version.json with its channel, source commit, engine revision and WebAssembly digest. Generated site files are separate from the repository.
