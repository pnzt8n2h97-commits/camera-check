# camera-check: project handoff

## What this is
A tool for a photographer who tethers a camera to Capture One on a Mac. It answers: is the camera connected over USB, is the cable carrying data, how fast is the link (Gb/s and GB/s), and how many megapixels is the camera.

## The user
Not a developer. Wants plain, step-by-step instructions, one step at a time. Explain what each command does before running it. Ask before running anything that changes their system. Has Mullvad DNS set up; an earlier problem was leftover Ollama env vars (ANTHROPIC_BASE_URL etc.) pointing Claude Code at localhost. Those were being removed from their shell startup files.

## What exists (all in this folder)
- `Cargo.toml`: no dependencies, size-optimized release profile.
- `src/main.rs`: the CLI. `camera-check` (one-time check, exit 0 found / 1 not found / 2 scan failed), `--watch` (live connect/disconnect events), `--all` (list every USB device).
  - macOS reads `system_profiler SPUSBHostDataType` (falls back to `SPUSBDataType`; on the user's Apple Silicon Mac only the Host one has data); Linux reads `/sys/bus/usb/devices`; Windows uses PowerShell (no link speed there).
  - Link speed: negotiated speed, USB generation, theoretical max GB/s, plus a verdict. It is the negotiated speed, not a measured transfer.
  - Megapixels: USB does not report them, so there is a built-in table (`SPECS`, about 90 Canon, Nikon, Sony, Fujifilm, Panasonic, OM System bodies), matched by exact normalized model name. Unknown models say "unknown" and are never guessed. Numbers were written from memory, not checked against spec sheets.
  - 4 unit tests (parsers, speeds, megapixel lookup). They pass on Linux.
- `build-dmg.sh`: on a Mac, builds a universal binary (arm64 + x86_64), wraps it in "Camera Check.app" (launcher opens Terminal running `--watch`), ad-hoc signs it, and makes `CameraCheck.dmg` with hdiutil.
- `.github/workflows/build.yml`: optional, builds the DMG on a GitHub macOS runner.

## NOT yet verified (first jobs)
1. Nothing has ever run on a real Mac or with a real camera. The previous environment was Linux with no USB and no macOS tooling.
2. The macOS parser first failed on the user's real Mac (it found no camera) because newer macOS uses `SPUSBHostDataType` and the labels "USB Vendor ID", "USB Product ID", "Link Speed". It was fixed using their real output, now a unit test (`mac_host_format_real_output`: Sony ILCE-7RM5 at 10 Gb/s behind VIA Labs hubs). Still to confirm on the real Mac that the fixed build detects the camera.
3. Run `cargo test`, `cargo build --release`, then `./build-dmg.sh`, fix anything that breaks.
4. Check the camera model name macOS reports matches the `SPECS` keys. Ask the user which camera they shoot and make sure it is in the table with a correct megapixel value.

## Next goal: a real pop-up app
The user wants a small floating, always-on-top status window that sits over Capture One and shows live camera status. The design is finished and already exists as working front-end code: `design/faceplate.html` (360x124 px, transparent page background, state set by `data-state="ok|slow|none"`, one entry point `cameraCheck.update({connected, mbps, model, mp})`). Screenshots of the three states are `design/faceplate-ok.png`, `design/faceplate-slow.png`, `design/faceplate-none.png` (the fonts were missing when they were taken, so the real fonts will look slightly narrower). Reuse the file as is; do not redraw it. Open `design/faceplate.html?demo` in a browser and click to cycle the states. Design details:
- 90s car-stereo faceplate look: dark brushed-metal bezel, "CAMERA CHECK  CC-9000" nameplate, a knurled knob with an orange notch that turns to show link quality (right = fast, left = slow, down = no camera).
- Dot-matrix LCD readout with scanlines and glow, two lines, e.g. `EOS R6  20MP` and `5Gb/s  0.6GB/s`; small indicator flags LINK / USB3 / SLOW; a round CAM LED.
- Colors: green = connected and fast, amber = connected but slow (USB 2 speed), red = no camera. Never rely on color alone: the text changes too.
- Draggable, and it snaps to the nearest screen corner when released.
- Keep the CLI working. Reuse the detection code from `main.rs`; consider splitting it into a library module.

## Suggested build plan (confirm with the user before starting)
Because the design is already HTML/CSS, build the pop-up as a Tauri app:
- A borderless, transparent, always-on-top window (360x124) showing `design/faceplate.html`. The page already has `data-tauri-drag-region`, so dragging works from anywhere on the plate.
- The Rust side reuses the detection code, checks every ~1.5 s, and calls `cameraCheck.update({...})` with `connected`, `mbps`, `model`, `mp`.
- On drag end, snap the window to the nearest corner of the current monitor with a 16 px margin.
- Bundle Barlow Condensed and VT323 locally instead of loading them from Google Fonts.
- Tauri can also produce the .app and .dmg, which would replace `build-dmg.sh`.
- Check the current Tauri docs for the window options (no decorations, transparent, always on top) and macOS bundling, and tell the user any tradeoffs first: extra tools to install (Node/npm or cargo-tauri) and a longer first build.
- If Tauri turns out to be a poor fit, say so and propose an alternative rather than redrawing the design in another toolkit without asking.
- Done means: it runs on the user's Mac, shows the real camera when plugged in, shows red when unplugged, shows amber on a USB 2 cable, and installs from a DMG.

## Working rules
- Build and test on this Mac, with the camera plugged in, before saying anything works.
- Keep instructions short and in order. Tell the user what to expect and what to send back if it fails.
