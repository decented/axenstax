# Android releases

Run `./check.sh` from the repository root. Build one target at a time.
The [APK script](build-apk.sh) lists the Android SDK, NDK and JDK inputs.
For an update, set `ANDROID_KEYSTORE` and `ANDROID_KEYSTORE_PASS_FILE` to the
existing release credentials kept outside the checkout. Keep passwords and
signing links out of command lines, logs and git. With no release key the
script makes a development build.

```sh
PROFILE=release JOBS=1 tools/packaging/android/build-apk.sh
```

The APK is in `tools/packaging/android/out/`. Verify the package, version and
signing certificate. Test an update over the previous release with private
test worlds and follow the [phone and tablet checks](../../../docs/test-sheets/2026-12-12-mobile.md).
Retain the old app data if an update fails.

## Publish the same file to Zapstore

Use the authorised publisher with the existing app listing. Keep the signer
connection in the local environment. These commands assume a configured
`zsp` with JSON checks and Python 3.11 or later. Use the installed publisher
executable compatible with the signer. Run from the tagged release checkout
after the versioned APK is available on GitHub. Download it into a separate
directory first and set `download` to that file's path.

```sh
set -e
sha=$(zsp check --json zapstore.yaml | python3 tools/packaging/android/verify-zapstore.py "$download")
zsp publish --commit "$(git rev-parse HEAD)" --apk-hash "$sha" zapstore.yaml
```

The [manifest](../../../zapstore.yaml) follows the local APK alias. The check
compares it with the release download, Cargo version, certificate and existing
listing before selecting a hash. It refuses a repeat version. After publishing,
read the catalogue separately and verify the version code and the SHA-256 of
the file it serves. If signing times out, check for publication before trying
again. The GitHub release and the catalogue can update at different times.
