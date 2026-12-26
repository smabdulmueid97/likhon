# Likhon

> **Pre-release.** No installers are published yet. Version 0.1.0 is a scaffold with 1 placeholder screen and a smoke command. Editing and export arrive in later tickets. Download buttons go live only when a draft release is checked and published by hand.

Offline subtitles that get Bangla and Arabic right.

The editor screen opens SRT and VTT files, lists cues, edits text and times, shows text issues, and exports SRT or VTT. The document lives in Rust, the page only sends commands. Nothing in this build uploads a file.

## Download

No release is published yet, so there is no download link to click. The website in `website/` shows Coming soon buttons until a draft release is checked and published by hand.

| System | File | Built in CI | Launch checked in CI | Tried on a real device | Signing state |
| --- | --- | --- | --- | --- | --- |
| Windows | `.exe` installer | Yes, Release run 13 | Yes, silent install then smoke line | No | Unsigned. Windows may show a warning on first open. |
| macOS 10.15 or later | `.dmg`, universal build target | Yes, Release run 13 | Yes, dmg mounted then smoke line | No | Unsigned and not notarised. macOS may block first open until the user allows it in Settings. |
| Android | `.apk`, arm64 release build only | Yes, Release run 13, 6.58 MiB | Yes, CI emulator launch | No | Tag builds are release signed and fail when the keystore secrets are missing. Manual runs are debug signed test builds. CI verifies with apksigner and fails at 15 MiB or more. The x86_64 build is for the CI emulator only and is not released. |
| iOS | `.ipa` | Yes, Release run 13 | Yes, CI simulator launch line | No | Unsigned sideload build only. It is not an App Store install and it needs a sideload tool plus a signing identity the user controls. |

No Apple Developer payment is part of this phase. A normal iOS install needs Apple signing, so this repo states the limit in plain words instead of claiming a store ready file.

## What works in 0.1.0

The Rust core crate reads, edits and writes SRT and VTT cues. Split, merge, shift, set start or end and sort all work in the core, and validation reports overlaps and bad ranges without fixing them. Bangla and Arabic cue text stays intact in the round trip tests, joiners and direction marks included, byte for byte. VTT cue settings are ignored on read and are not written back. 142 core tests pass, with 1,000 random cue lists in the property test and Bangla and Arabic fixture files for both formats. The text checker reports Bangla and Arabic problems with stable codes, broken conjuncts, stray joiners, vowel signs with no base letter, unbalanced bidi controls and Latin letters where Bangla or Arabic was expected among them. Layout checks use options with defaults of 42 characters per line, 2 lines per cue and 20 characters per second. Every code, severity, meaning and example sits in [docs/CHECKS.md](docs/CHECKS.md). It never edits the input. Where a safe fix is known it returns the corrected text as a suggestion for the caller to apply by choice. Grapheme counts treat a Bangla conjunct as one cluster. The core also decodes wav, mp3, flac, ogg and aac audio to 16 kHz mono and runs the Whisper tiny model behind a feature flag, with progress percent and cancel. The model is about 75 MB, is never bundled, and downloads on first run in a later ticket after a SHA256 check. Tiny model Bangla and Arabic accuracy is weak. A small model option arrives later. In v0.1 the mobile scope is editor and export only, with SRT import. There is no mobile transcription in v0.1. Mobile builds do not include the engine, so the apk stays under 15 MB. The macOS minimum is 10.15, because the transcription engine needs the filesystem support that arrived in that version. The Tauri 2 shell opens the editor screen on desktop and mobile build targets. The page is TypeScript strict, with 37 Vitest tests. The browser preview mock implements every command, and one golden file of 16 command cases is asserted against both the mock and the Rust document, so the preview cannot drift. The transcribe panel picks a media file and a model file through the system dialog, shows progress, cancels, and after a forced Bangla run that comes back mostly in Latin letters it shows a banner saying the model wrote Bangla in Latin letters and to try a larger model. Bundled subset fonts cover Bangla and Arabic in the editor and the caption overlay. Run the built app with `--smoke` and it prints one line, app name, version and platform, then exits with code 0 and no window. CI uses that line as a launch check after a silent Windows install and after mounting the macOS dmg.

## Known issues

No release is published yet and no build has been tried on a real device. Windows and macOS builds are unsigned, so both systems may warn or block on first open. The iOS file is an unsigned sideload build, not an App Store install. Manual Android builds are debug signed test builds until the release keystore is set. The Whisper tiny model is weak for Bangla and Arabic. In the CI transcript check it wrote Bangla speech in Latin letters, and it heard one English word wrong, Bangla as Bangladesh. The model download on first run is not wired yet. The T7 editor is a checkpoint build. Browser flow tests and real device file handling are still owed before v0.1. The model download on first run is not wired, so transcribe needs a model file picked by hand. In the browser preview the transcribe run returns labelled preview segments, no model runs there.

## Build from source

Install Rust and Node 24, then run these commands from the repo root.

```sh
cargo test -p likhon-core
npm install
npm run check
npm run tauri dev
```

Android and iOS builds need the Android SDK and Xcode on the build machine. The release workflow sets those tools up on GitHub runners.

## Layout

`crates/likhon-core` holds the subtitle model. `src-tauri` holds the Tauri 2 shell. `ui/src` holds the TypeScript editor page, compiled to `ui/app.js` by esbuild, and `ui/fonts` holds the bundled subset fonts with the full OFL text and copyright notice beside each font file. Neither font declares a Reserved Font Name, checked 26 December 2026, so the subsets keep their names. `website` holds the GitHub Pages site, with a Supabase config file that stays empty until public keys are set.

## Licence

MIT. See `LICENSE`. Whisper and font licences are recorded in `NOTICE`. Neither is bundled in 0.1.0 yet.
