# Release notes for builders

Pre-release. No installers are published yet.

Tag a version like `v0.1.0` to run the release workflow. It builds 4 files, smoke checks each platform, then creates a draft GitHub release with `SHA256SUMS.txt`. A person checks the draft and publishes it by hand. Running the workflow by hand builds and smoke checks only, with no release.

Files in the draft:

| File | Build | Launch check in CI |
| --- | --- | --- |
| `likhon-windows-x64.exe` | NSIS installer, unsigned | Silent install with `/S`, then run installed app with `--smoke` |
| `likhon-macos-universal.dmg` | Universal Apple silicon and Intel, unsigned, not notarised | Mount dmg, run app binary with `--smoke` |
| `likhon-android.apk` | Arm64 release build only, release signed on tag builds, debug signed as a test build on manual runs | apksigner verify, part sizes printed, under 15 MiB gate, then a separate x86_64 release build for the emulator install, launch and process check |
| `likhon-ios-unsigned.ipa` | Unsigned, sideload tools only | Simulator build and install, bundle name and version logged from the installed app plist, launch pid checked, then unsigned ipa export |

The smoke command prints `Likhon <version> <platform>` and exits 0 with no window.

## Android signing secrets

Never commit a keystore, a keystore password or a key password. The repo gitignore blocks keystore files, but secrets still belong only in GitHub Actions secrets.

Tag builds set release signing mode and fail before signing when any of the four secrets below is missing, so a tag apk can never ship debug signed by accident. Manual workflow runs and the emulator apk always use debug signing mode, even when the secrets exist. CI signs those with a throwaway debug key generated on the runner and prints DEBUG SIGNED in the log and the job summary. That apk installs for testers who allow the source, and it must be called a test build. It is not a debug build and it is not release signed.

Passwords reach apksigner through environment variables, never through command line arguments, and the decoded keystore is removed on exit even when signing fails. The check step prints the full apksigner verify output, including the signing certificate SHA256 digest, and copies that digest line into the job summary. No password or keystore content is printed.

Size rules for the placeholder apk: release build only, arm64 only in the shipped file, x86_64 only for the emulator, Cargo release profile with opt-level z, LTO, one codegen unit, panic abort and strip. CI runs `scripts/android-apk.sh check`, which runs apksigner verify, prints the largest apk parts and every asset, fails on a second ABI, a model file, a debug file, a key file or an asset over 1 MiB, and fails when the apk reaches 15 MiB.

For a release signed apk, set these repository secrets:

| Secret | Value |
| --- | --- |
| `ANDROID_KEYSTORE_BASE64` | Base64 text of the release keystore file |
| `ANDROID_KEYSTORE_PASSWORD` | Keystore password |
| `ANDROID_KEY_ALIAS` | Key alias inside the keystore |
| `ANDROID_KEY_PASSWORD` | Key password |

CI decodes the keystore into the runner temp folder, signs with zipalign and apksigner, then deletes the decoded file. Losing the keystore or its passwords means later apk files cannot update installs made from earlier signed files, so keep an offline backup outside the repo.

## iOS limit

The ipa is unsigned. It suits sideload tools only, where the user signs with an identity they control. Do not call it an App Store build. A normal iOS install needs Apple signing.

The Pages workflow publishes `website/` only. Set the repository Pages source to GitHub Actions before the first deploy.

Third party licences for Whisper and the Noto fonts are in `NOTICE` at the repo root. Neither is bundled in 0.1.0 yet.
