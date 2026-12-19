# Release notes for builders

Pre-release. No installers are published yet.

Tag a version like `v0.1.0` to run the release workflow. It builds 4 files, smoke checks each platform, then creates a draft GitHub release with `SHA256SUMS.txt`. A person checks the draft and publishes it by hand. Running the workflow by hand builds and smoke checks only, with no release.

Files in the draft:

| File | Build | Launch check in CI |
| --- | --- | --- |
| `likhon-windows-x64.exe` | NSIS installer, unsigned | Silent install with `/S`, then run installed app with `--smoke` |
| `likhon-macos-universal.dmg` | Universal Apple silicon and Intel, unsigned, not notarised | Mount dmg, run app binary with `--smoke` |
| `likhon-android.apk` | Debug signed by default, release signed when secrets below are set | Emulator install, launch, process check, log tail |
| `likhon-ios-unsigned.ipa` | Unsigned, sideload tools only | Simulator build, install and launch, then unsigned ipa export |

The smoke command prints `Likhon <version> <platform>` and exits 0 with no window.

## Android signing secrets

Never commit a keystore, a keystore password or a key password. The repo gitignore blocks keystore files, but secrets still belong only in GitHub Actions secrets.

With no secrets set, CI builds a debug signed apk for testing. That apk installs for testers who allow the source, and it must be called a test build.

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
