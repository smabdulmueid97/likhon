# Likhon

> **Pre-release.** No installers are published yet. Version 0.1.0 is a scaffold with 1 placeholder screen and a smoke command. Transcription, editing and export arrive in later tickets. Download buttons go live only when a draft release is checked and published by hand.

Offline subtitles that get Bangla and Arabic right.

Version 0.1.0 is a scaffold with 1 placeholder screen. The screen shows the app name, the platform and the version. Transcription, editing and export arrive in later tickets. Nothing in this build uploads a file.

## Download

Release files live at https://github.com/smabdulmueid97/likhon/releases/latest when a release is published. The website source sits in `website/` for GitHub Pages.

| System | File | Signing state |
| --- | --- | --- |
| Windows | `.exe` installer | Unsigned. Windows may show a warning on first open. |
| macOS | `.dmg`, universal build target | Unsigned and not notarised. macOS may block first open until the user allows it in Settings. |
| Android | `.apk` | Debug signed by the build tools in this phase. Install needs user approval for the source app. |
| iOS | `.ipa` | Unsigned sideload build only. It is not an App Store install and it needs a sideload tool plus a signing identity the user controls. |

No Apple Developer payment is part of this phase. A normal iOS install needs Apple signing, so this repo states the limit in plain words instead of claiming a store ready file.

## What works in 0.1.0

The Rust core crate reads and writes SRT and VTT cues. Bangla and Arabic cue text stays intact in the round trip tests. The Tauri 2 shell opens the placeholder screen on desktop and mobile build targets. Run the built app with `--smoke` and it prints one line, app name, version and platform, then exits with code 0 and no window. CI uses that line as a launch check after a silent Windows install and after mounting the macOS dmg.

## Build from source

Install Rust and Node 24, then run these commands from the repo root.

```sh
cargo test -p likhon-core
npm install
npm run tauri dev
```

Android and iOS builds need the Android SDK and Xcode on the build machine. The release workflow sets those tools up on GitHub runners.

## Layout

`crates/likhon-core` holds the subtitle model. `src-tauri` holds the Tauri 2 shell. `ui` holds the static screen. `website` holds the GitHub Pages site, with a Supabase config file that stays empty until public keys are set.

## Licence

MIT. See `LICENSE`.
