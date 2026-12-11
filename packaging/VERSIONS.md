# Versions and releases

## One version for all of Fenix

The desktop client, the server and the Android app share one version: `version` in the root
`Cargo.toml`. `mobile/Cargo.toml` must match it (the APK build refuses otherwise). Change it only with:

```
packaging/bump-version.sh 0.3.1
```

Format `0.MINOR.PATCH`, or `0.MINOR.PATCH-beta.N` for test builds:

- MINOR: new features, or any change to the client/server protocol. A client and a server with the
  same MINOR work together. The server publishes its version on `/.well-known/fenix`.
- PATCH: fixes only.
- Every build handed to someone gets its own number. No `-2`, `-fix` or other suffixes.

The Android `versionCode` comes from the version (`packaging/version-code.sh`):
`MAJOR*1000000 + MINOR*10000 + PATCH*100 + N`, with `N` the beta number, or 99 for the final
version (so `0.4.0` comes after `0.4.0-beta.3`).

## Releasing

1. `packaging/bump-version.sh X.Y.Z`, commit, push.
2. Run the **Release** workflow (Actions, `workflow_dispatch`): it builds the client and server
   `.deb` packages and `SHA256SUMS.txt` into a draft release `vX.Y.Z`.
3. `packaging/release-android.sh vX.Y.Z`: builds the APK (arm64 and armv7, signed with the release
   key `~/.android/fenix-signing/`) and attaches it with `fenix-android.json`.
4. Publish the draft. Mark betas as prerelease.

## Updates

- Desktop: checks the GitHub releases at start-up and every 6 hours. An installed `.deb` is updated
  in place through `pkexec apt-get install` (the desktop asks for the password), then Fenix restarts.
  Betas are offered only with the beta channel enabled in the settings.
- Android: reads `releases/latest/download/fenix-android.json` and offers the APK. Only the latest
  published non-beta release counts. All APKs must be signed with the same release key, otherwise
  Android refuses the update.
- Server: `apt install ./fenix-server_X.Y.Z_amd64.deb`, then `systemctl restart fenix-server`.
