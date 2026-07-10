# Release builds

Meetily has platform-native release workflows for Windows x64 and Apple Silicon
macOS. The macOS `aarch64-apple-darwin` artifact supports M1, M2, M3, and M4
machines, including M2 Pro and M2 Max MacBook Pro systems.

## Unsigned verification builds

Run the workflows manually with **Build type** set to `release`, **Sign the
build** disabled, and **Upload build artifacts** enabled:

- `Build and Test - Windows` produces an MSI and an NSIS setup EXE.
- `Build and Test - macOS` produces an arm64 DMG and app bundle.

Unsigned builds use `frontend/src-tauri/tauri.unsigned.conf.json`, which disables
updater artifacts. Each workflow verifies the expected installer types and
uploads `SHA256SUMS.txt` with the packages.

Unsigned artifacts are suitable for internal testing. Windows SmartScreen and
macOS Gatekeeper can warn or block them on another machine.

## Public production distribution

Public releases must be rebuilt with **Sign the build** enabled after the fork
has its own credentials. Forks do not inherit upstream repository secrets.

macOS requires these GitHub Actions secrets:

- `APPLE_CERTIFICATE`
- `APPLE_CERTIFICATE_PASSWORD`
- `KEYCHAIN_PASSWORD`
- `APPLE_ID`
- `APPLE_ID_PASSWORD` or `APPLE_PASSWORD`
- `APPLE_TEAM_ID`
- `TAURI_SIGNING_PRIVATE_KEY`
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`

Windows requires the DigiCert KeyLocker secrets used by
`.github/workflows/build-windows.yml`, including `SM_HOST`, `SM_API_KEY`,
`SM_CLIENT_CERT_FILE_B64`, `SM_CLIENT_CERT_PASSWORD`, and
`SM_CODE_SIGNING_CERT_SHA1_HASH`. Signed updater builds also require the Tauri
updater signing secrets.

Do not publish an unsigned artifact as a trusted production installer. Signing
and Apple notarization are release credentials, not build-time code changes.
