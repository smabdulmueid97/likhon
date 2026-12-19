# Release notes for builders

Tag a version like `v0.1.0` to run the release workflow. Desktop files go to the GitHub release through the Tauri action. Android and iOS files upload as workflow artefacts in this phase, so a person checks them before attaching files to a release by hand.

The iOS job builds without signing. Its `.ipa` suits sideload tools only. Do not call it an App Store build.

The Pages workflow publishes `website/` only. Set the repository Pages source to GitHub Actions before the first deploy.
