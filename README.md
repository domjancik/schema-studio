# Schéma Studio

Schéma Studio is the primary UI for Schéma on Windows and WebGPU. Studio starts in local capture mode. Desktop builds can send output directly. Connecting a remote node is a separate action.

## Desktop downloads

[Download the latest portable build](https://github.com/domjancik/schema-studio/releases/latest) or [open Studio online](https://schema-studio.domj.net/). Extract the whole archive to a writable folder and launch **Schema-Studio**. Keep the saves folder when upgrading. The downloads are unsigned. Windows x64 is the primary target. macOS Apple Silicon and Linux x64 are experimental. Some native features such as clipboard shortcuts and image file dialogs are Windows-only.

Version tags on main publish the web build and start the desktop workflow. The latter checks the engine lock, builds all three binaries, runs each engine headlessly and publishes the archives and SHA256SUMS together. A manual desktop workflow run builds and tests without publishing.

## Projects and recovery

Open **Projects** and click the project name to rename it. **Save** writes the active project. **Save copy** opens an independent copy under a new ID. Projects with the same name are distinguished by the first eight characters of their ID. Select a project to open it. If the current draft has unsaved edits, select the entry again to confirm.

Desktop Studio creates projects under `saves/projects/<uuid>/` in its working directory. **Open folder** accepts the absolute path of a folder containing `schema.json`. **Save as…** takes a new absolute directory path. Move the entire folder to another machine. The engine owns the bundle, stacks, resources and Show. Studio stores layout, navigation and local history under `studio/editor.json`. A project with no Studio data opens with the default layout. Use one writer at a time. If the project changes on disk, reopen it or save a separate copy.

The browser stores the engine file set in local storage for the current site and browser profile. Browser quotas apply to projects, history and backups. Export a bundle for transfer before clearing site data. A bundle exported from a saved project carries its project ID and reusable stacks. It omits the Studio layout and local undo history. If that ID is already in the library, open the existing project or use **Save copy** to keep both.

Opening Projects converts readable numbered saves into named projects. The old JSON files or browser entries remain available. **Recover previous save** restores the last backed-up version into the editor. Save explicitly to keep it. Desktop backups live under `saves/recovery/<uuid>/`.

### This computer

On desktop, save or open a project and expand **Transport → This computer**. Set a local frame rate, a target for the selected Art-Net destination or the Open DMX device serial. Clear a field to inherit the authored value. The local device picker also supports a serial override. Changes are stored immediately in the engine machine directory under `overrides/<uuid>.json`. They stay out of the project, bundles, undo and node edits. A new copy starts with no overrides.

Review the resolved destinations and FPS before choosing **Start sending**. Changing local settings requires stopped output. Invalid settings prevent arming. Loading or recovering a project always leaves output off.

## Pair a phone or another Studio

**Share a desktop session.** In desktop Studio open **Widgets → Node → Remote access** or search for **Remote access** in the command palette. Select the private IPv4 address for your trusted network and choose **Enable remote access**. Allow incoming TCP 8787 only on the trusted network if your local firewall prompts. No separate node is required. Sharing starts off and never arms physical output.

**On the phone**, join the same Wi-Fi. Scan the QR code or type the desktop’s full address, including `http://` and `:8787`, into the browser. Both routes open the hosted Studio pairing screen with the address filled in. Check it against the desktop, tap **Enter pairing PIN**, enter all four digits and allow local network access if asked. The desktop serves the engine API and redirects the browser to the hosted WebGPU client. The first visit requires internet access.

If an older desktop returns **403** when you type its address, scan its QR code instead. You can also open [Studio](https://schema-studio.domj.net/), choose **… → Node connection** on mobile or **Widgets → Node** on desktop, enter the displayed HTTP address and select **Pair**.

**Control the session.** Monitor live output or use **Perform**. Arm the controls before changing gains. Use **Edit** to open a draft, change existing fixture layers or dimmers, preview on the host, stop to return to playback, or explicitly commit. Save stays local. Remote changes can affect real lights if the host has enabled output. Keep hardware, patching and startup configuration on the host. Snapshots in an embedded session are held by that running engine. Save the desktop project separately. Multiple clients can sign in. Only one owns a preview at a time.

**Disconnect.** Sign out in the Node panel. On desktop use the **Sharing** indicator or the Node panel to stop sharing for everyone. Restarting generates a fresh PIN. Pairing tokens live only in memory for up to eight hours. Closing a browser tab may leave the server session valid until expiry, so stop sharing when finished.

**Existing nodes.** Use a schema-rs build with the [paired API](https://github.com/domjancik/schema-rs/blob/d353d1234090b429ac4235f2f3c4be362eadb7fe/docs/studio-remote.md). Configure the node's own `SCHEMA_TOKEN` and explicitly set `SCHEMA_STUDIO_ORIGINS` to `https://schema-studio.domj.net`, adding `,https://schema-preview.domj.net` only if wanted. Restart according to your node's normal procedure. A device portal also needs the same origins in its `studio_origins` array. Choose **Pair** with the engine PIN or a long token over HTTPS. The portal admin login is separate. Older nodes use **Engine** on desktop and do not gain cross-origin web support until updated.

**Network limits.** The desktop accepts both official Studio browser origins. HTTP on a trusted LAN is unencrypted, including the PIN, session token and project. Never forward this port to the internet. For encrypted access use trusted HTTPS termination that preserves Origin and the token header. Some browsers block HTTPS-to-LAN HTTP requests even with permission. Try an up-to-date Chrome browser with the private IP address, or use a trusted HTTPS endpoint. No cloud relay is used.

## Install the web app

Open Studio over HTTPS in a WebGPU browser. On a phone, tap **… → Install Studio**. On desktop, open the command palette with **Ctrl+K** or **⌘K** and search for **Install Studio**. If the browser requires manual installation, Studio shows the steps. In Safari on iPhone, use **Share → Add to Home Screen** and enable **Open as Web App** when offered.

Preview and stable have separate names, origins and storage. Complete the first load online before relying on offline startup. The service worker keeps a verified copy of the static editor while browser storage is available. Save your projects separately. Remote nodes still require a connection.

Online launches request current files. An updated offline copy takes over after all Studio windows and tabs on that origin close. Studio never forces a refresh of an active session.

## Precision wheel and Handheld mode

Hold a numeric slider or a driver endpoint, or right-click it with a mouse. For the selected Block, use **W**, the dial in a wide Inspector header, or hold **Inspect** on the phone tab bar. A regular tap still opens the usual editor.

- Swipe the ridged wheel left to decrease or right to increase. The whole wheel responds the same way, starting at the current value. The readout above stays visible while you swipe.
- Tap **Fine** for 10× finer adjustments. Minus and plus make individual adjustments. Tap the value above the wheel for exact entry. For a color Block, step between RGB channels or tap the swatch for the full picker.
- The standalone wheel’s bottom arrows step between editable numeric parameters, including driver endpoints. A driven value shows **Live** separately from its editable fallback. Unmapped Select inputs keep their raw driver behavior.
- A completed Block gesture uses one normal edit. Changes can affect already-running output just like the original control. The wheel never arms output. Use Escape to cancel an active drag, then Escape again to close.

**Handheld** is an optional prototype in the same editor. Hold the bottom **Stack** tab for half a second on a phone, choose the top ellipsis → Handheld mode, or use **Shift+H**. Tap the fixture name or layer number above the wheel to search and jump directly. Director is at the top of the fixture list. The layer picker shows names, root Blocks and empty or disabled layers. Use the arrows to step one at a time. The directional pad goes up to an input, down to its owner, and across the visible row in evaluation order. Left and right continue across parent boundaries, skipping gaps and folded inputs. Inline drivers participate when visible. The cable button enters the current parameter's driver. Return with the owner button. Close with × to restore the previous workspace. The mode is temporary.

The Stack and Inspect tabs open their hold actions while your finger is still down. On phones with less than 740 logical pixels of visible height, Handheld hides the duplicate Stack header and uses an icon bar. If the keyboard leaves too little space for the controls, they return with your selection after it closes.

In Handheld, use the top row to choose the fixture and layer. Tap the **parameter name** in the second row to search all editable fields for this Block, or use the arrows at either end of that row. The list follows the selected mode. Position and rotation use separate axes. Select thresholds and Switch cases appear per input.

- Swipe a stepped wheel to choose a named option, or tap **List**. The option takes effect on release. Switching modes still asks before clearing cases.
- Tap a toggle, text value or reference to open its normal control. For a driven property, the wheel changes its fallback and the cable enters its driver.
- Swipe the hue wheel or tap its value or swatch for the color picker. Neutral colors open the picker directly. The RGB channels are separate steps.

Tap **+ Driver** beside a supported parameter to attach an oscillator. For **Look Modifier → Tint**, use the cable beside the swatch to attach a color source initialized to the current tint. Tap **Driver** to manage the connection. **Open** enters its Stack, where **Edit Block → Exchange** changes the source. Return to the owner with the down arrow. **Remove** asks for confirmation before disconnecting the full tree and restoring the fallback. **Edit Block → Undo** restores the connection and mapping.

Drag either range caret, tap an endpoint to type a value, or choose **From** or **To** for the precision wheel. Reversed ranges work too. **Select → Value** passes raw values through until you choose **Map range**. **Use raw** removes the mapping. Color drivers have no numeric range.

On an empty layer, tap **Start Stack** to choose the first Block. On a populated layer, tap **Edit Block** below the directional pad to add an input, wrap below the selected Block, or exchange it. **Move** previews each destination on the Stack. Choose **Branch** to carry inputs or **Block only** to leave them behind when available. Use **Previous** and **Next**, then **Place here** to commit one edit. Moves stay within the current Stack or driver. **Remove** offers a separate confirmation, including an option to keep inputs where the structure permits. Undo and redo are in the same panel.

In Handheld, arrow keys walk the tree. With the standalone wheel, arrows nudge values. In both modes, comma and period step parameters in the editor, and minus and equals nudge. Search **Navigation** under Keyboard shortcuts for the assignable commands. Named input triggers can use the same command IDs.

The dependency-free framework modules in [ui_core](src/ui_core.rs) provide the encoder, numeric scales, semantic intents and ordered tree traversal. The [Studio adapter](src/handheld.rs) resolves live selection, editor context and authoring commands. To exercise the core without Studio or a renderer, compile `rustc --edition 2024 --test src/ui_core.rs -o target/ui-core-tests` and run the resulting binary.

## Driver ranges

A driven parameter shows the engine's current value in mint. The fallback is the saved value used without the driver. For numeric mappings, drag the top violet caret for **From** and the lower white caret for **To**. The mint dot follows the driven value. Cross the endpoints to invert the mapping. Click or tap a number for exact entry, or use arrow keys on the inline number controls. A dash means there is no current reading.

## Block library

Use **All Blocks** in the library or inline picker to choose Favorites, Recent, Suggested or a project group. Search and category filters apply inside that list. The bookmark saves a personal favorite. Use **…** on a row to reorder favorites or add a Block to a group. Choose a group and use **Edit this group** to rename, move or remove it. Missing plugin IDs stay in the project and can be managed there. Project palette changes use normal undo, redo and project saves.

Favorites and the last 128 local insertions and exchanges live in browser storage or `saves/studio-blocks-v1.json` on desktop. Recent lists distinct Blocks newest first. Suggested weighs frequency, recency, nearby Blocks and the driven parameter. Inline suggestions omit connection warnings. Deleting or undoing an insertion within six edits removes it from the log. **Clear local history** leaves favorites intact. No usage data goes into the project or to a server.

Choose **Filters** to combine one verb (Create, Modify, Combine or Action) with a tag, such as Value, Color or Selection. **All verbs** and **All tags** clear each filter separately. These filters also work in the inline picker. Search includes catalog keywords and older names.

## Block families and older projects

Use **… → Insert by Mode** in the library, or change **Mode** in Inspector, Quick Edit or Handheld. Searching for an old key such as `Create.Color.Flash.BPM` selects **Flash · BPM**. Favorites, Recent and project groups point to the family. If several favorites become one Block, the first keeps its place.

| Block | Modes |
| --- | --- |
| Edge | Rising, Falling, Both |
| Position and Rotation | Vector, XYZ |
| Flash | Timed, BPM, Beat |
| Pixel pulse | Continuous, Cannon, Manual |
| Pixel distance | Point, Axis, Plane |

Changing Mode restarts the effect on its next evaluation. Values, drivers and ranges stay with the Block. An **Inactive** link marks a driver that the current mode skips. Tap the link to choose a mode. Switch back to resume using the stored settings.

**Map range** accepts both source and output limits. Old MapTo Blocks keep a source of 0–1. Controller, Distance, Set global color and Expression also accept their old keys on import. Saving writes the current keys. Use **Save copy** before replacing a project you still need in an older version.

Movement Looks work across XYZ and Vector and preserve the destination mode. Use **All layers** to capture driven positions or colors. Review any older PanTilt patches that manually compensated for rotation Y/Z. The engine now writes Pan to X and Tilt to Y.

## Drivers and recipes

In **Inspector**, use the cable for a quick driver or the adjacent arrow for suggestions. Position, rotation and color show a **Whole** button and separate component buttons such as **X** or **B**. In **Handheld**, tap the cable beside the parameter, then **Components & recipes** or **Driver recipes**. Pick a recipe to attach it in one undo step. Tap the driver to edit its Stack. Disconnecting a component restores the corresponding live value from the whole driver, or the authored fallback when there is no whole driver.

The engine evaluates the base property, the whole driver and then individual components. A whole driver reads position, rotation or the first color. Components read numbers. **Map range** adds endpoints for raw axes and expression controls. Resetting the range restores their unscaled input. Color channels and normalized group coordinates use 0–1 by default.

**Group bounds** maps normalized coordinates into the selected fixtures’ bounding box. Leave Group empty for the full layout. Try **Wander with oscillating height** on Position to explore an editable tree with a whole vector and a separate Y driver. Older Group Center, XYZ, Slide and Random Blocks open as Group bounds. Use **Motion** to switch between Coordinates, Slide and Random.

On **Script.Value** or **Script.Pixel**, choose **+ Parameter** in Inspector or **Edit → Params** in Handheld. Enter a name such as `gain`. The numeric control starts at 1 and can take a driver. Use `gain` directly in Code, for example `(0.5 + 0.5 * sin(t)) * gain`. Use **Manage** to remove the parameter and its driver together. Update any references in Code first.

Studio reads suggestions from the pinned engine. On paired checkout it uses the node’s catalog order and offers compatible recipes shared by both engines. A node without these endpoints can still connect. The remote catalog stays in memory until disconnect.

## Routing inputs

Choose **Combine** and **Selection**. Use **Mode** in the Inspector, Quick Edit or on the Block. The library's **… → Insert by Mode** opens the preset list. Searching for a specific mode such as **Crossfade** inserts the corresponding Block with that mode set.

- **Select** picks or blends ordered inputs. Index starts at zero. A driver attached to Value passes its raw signal, so Fixture index can reach the third input and beyond. Choose **Map range** to explicitly remap the signal. Resetting the range returns to raw input.
- **Switch** matches groups, local times or fixture IDs. Edit one case per input using the group picker, a 24-hour time or the fixture picker. Changing modes asks before clearing existing cases. Undo restores both mode and cases. Strict keeps the legacy time comparison.
- **Priority** chooses the latest change, highest level, first active input or last active input.

Thresholds and cases follow input positions in evaluation order. Blank entries use engine defaults. Old Pick and Crossfade projects are migrated by the engine on load. Personal favorites pointing to the same new Block become a single bookmark at the first position.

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

Open http://127.0.0.1:8751 in a browser with WebGPU. The loopback server and release packager generate the service worker from the same file list. To check installation, offline launch and update behavior, run `node --test release/pwa.test.cjs` with Chrome and `playwright-core` available. The test uses a disposable browser profile.

To build and test on Windows with the MSVC build tools installed, run these commands after the engine fetch.

```powershell
cargo +1.96.0 test --locked --release --lib
cargo +1.96.0 build --locked --release --bin atelier
Copy-Item target/release/atelier.exe Schema-Studio.exe
.\Schema-Studio.exe
```

The internal crate and legacy browser keys retain the original identifier for compatibility. Project folders use the `schema-folder:` key prefix. Saves in different browser origins are independent. Export a bundle before switching domains and reopen it at the destination.

With Chrome and `playwright-core` available, run `node --test release/projects.test.cjs` to exercise the mobile Projects panel, duplicate names, migration of a legacy save and reopening across page reloads. The test uses disposable local storage.

## Opening the Director stack

Choose **Director** in the Stack header or above the fixture list. The clapperboard icon opens Director in narrow panels. The active target turns mint. Choose a fixture to return to its stack.

Using the header of a pinned Stack changes that pane alone. Selecting Director from Fixtures opens it in a Stack that follows selection. In Show, the Selection panel also offers Director when edits are unlocked.

## Dim color

**Dim color** (`Modify.Color.Dim`) has one brightness parameter, **Value**. At 0 the output is black. At 1 the original RGB passes through. Attach a driver to Value to animate brightness or expose its range endpoints to Looks. The Program intensity control adjusts the same parameter.

Older projects and Studio sessions can still be opened. The engine migrates the previous Amount parameter, its driver and its range. If both keys exist, an explicitly driven or non-default Value takes precedence. Studio also updates saved driver navigation and pinned controls. Reopening a session leaves the original file untouched until you save.

## Choosing colors

Click a color value in the Inspector, a Block, or Show. Drag the hue strip, then drag right for saturation and up for brightness. Valid colors preview immediately on compatible local sources. **If desktop output is already live, the lights can change before Apply.** An incomplete entry holds the last valid preview. Hold the first swatch to compare with the running source. Release it to resume previewing. The reset arrow restores the original picker value.

**Apply** or Enter sends the edit to its owning control. **Cancel** or Escape returns to the current running source, even if playback advanced. With Perform locked, Program changes remain temporary until released. Pin the picker to keep it open after Apply and switch fixtures from the list. Switching drops uncommitted changes. Program and Spatial preview matching color sources on the first layer. Applying Spatial tint sets up the effect. Marker colors change the editor only. During an explicit node preview, fixture color changes from the picker and Handheld wheel stream to the temporary draft at up to 20 updates per second. Compare or Cancel restores the prior draft. Apply or lifting the wheel keeps the change in your draft. Saving it to the node still requires a separate commit. A connection alone sends no color gestures. Director and driver-controlled colors cannot be auditioned on the node.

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

Open **Widgets → Transport** in the desktop application or choose **Routing → Transport** in Show. No separate server or node is required. Disconnect any remote node before enabling local output.

1. Choose **Open DMX** and select an FTDI adapter and the universe patched to Main, or choose **Art-Net** and set the destination IP addresses and ports. USB sends one universe at up to 40 fps. Art-Net sends the patched universes of Main and named destinations at up to 44 fps.
2. Choose **Enable output…** and review the physical destinations and universes. **Start sending** opens the sender. This can immediately change the lights. The live frame count and rate indicate successful writes to the driver or network socket. They do not confirm fixture reception.
3. **Blackout** mutes the engine's lighting output while the sender continues running. **Pause** holds playback. **Stop output** in the editor, Transport or Show ends transmission. Studio attempts a final zero frame to each active destination. A disconnected device or unreachable receiver can retain its last state.

The footer in the editor and Show also offers **Enable output…** and **Stop output**. After a successful manual stop, **Resume output** can restart the same reviewed routing in one click during this session. Replacing or reopening the project, a sender error or a one-second loss of fresh engine frames stops output and requires review. Saving, reopening and undo never arm the sender. Channel tests and debug focus require output to be off. Browser builds, isolated capture sessions and development reload sessions do not open transports.

### Editing while sending

Ordinary edits such as placement keep the sender running. For a channel or model change, review the old and new patch while the old routing continues. **Discard** leaves the project untouched. **Apply live patch** switches on a complete evaluated frame. Undo and redo use the same review. Changes to transport settings, removal of the last route and changes the engine cannot apply live require **Stop & apply** and a new output review.

Freed channels hold their last non-blackout values by default. Choose **Send zero** in review to clear the newly freed channels instead. Held values stay on the sender until reassignment or stop. Blackout overrides held values. The stage shows calculated output, so held values on retired channels are not visible there. In Routing or Transport, **Auto-apply** skips review for compatible changes on the same routes and universes and holds freed channels. This opt-in resets on stop.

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
