# Schéma Studio

A lighting and spatial programming editor for Windows and WebGPU. The editor starts in local capture mode. Connecting a remote node is a separate action.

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

## Compact keyboards

Backspace and Delete both remove the selected branch. Use **Shift+M → Remove Block** to remove just one Block where supported. **I** adds an input, **Shift+I** wraps the selection and **[** or **]** moves between panels. On Mac, use **Cmd+/** for help, **Cmd+[** and **Cmd+]** for navigation, **Cmd+Z** to undo and **Cmd+Shift+Z** to redo. **Cmd+,** opens shortcut settings. Use Ctrl in place of Cmd on Windows.

## Open DMX

Choose **Widgets → Transport → Open DMX**. The Windows app lists FTDI adapters through the D2XX driver. With a connected node, Studio requests that node’s inventory from `GET /api/output/devices`. Browser access depends on the node's origin policy. A standalone browser cannot enumerate local USB.

Select a device to set its serial in the local draft. **Refresh devices** keeps the saved choice even if disconnected. **Enter serial** works offline. An FTDI listing alone does not establish DMX compatibility. Inventory-only nodes cannot send Open DMX. Scanning and choosing a device leave hardware output off and do not reconfigure a node.

## Engine

[domjancik/schema-rs](https://github.com/domjancik/schema-rs) supplies the headless sources. See [engine.lock.json](engine.lock.json) for the immutable Git revision and SHA-256 checksums of LF-normalized inputs. Move an existing headless directory aside before changing revisions. The engine-local adapter applies guarded changes for live controls and map images to Cargo build outputs. License notices for bundled dependencies are in assets.

## Releases

Pushes to main build [Preview](https://schema-preview.domj.net). Only a pushed release tag of the form v1.2.3 on a commit reachable from main publishes [Stable](https://schema-studio.domj.net). Prerelease tags are ignored. Each site publishes version.json with its channel, source commit, engine revision and WebAssembly digest. Generated site files are separate from the repository.
