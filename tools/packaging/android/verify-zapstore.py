"""Match a Zapstore preflight on stdin to the signed GitHub release download."""

import hashlib
import json
import sys
import tomllib
from datetime import datetime, timezone
from pathlib import Path


HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
CERTIFICATE = "d27f95670c4c69720dc4b679b82cc54b0ad62b0e34b68a917a1e72ae88a1c642"


def require(ok, reason):
    if not ok:
        raise SystemExit(reason)


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def verify(check, download, version):
    major, minor, patch = map(int, version.split("."))
    code = major * 1_000_000 + minor * 1000 + patch
    expected = f"axenstax-engine_{version}_arm64-v8a.apk"
    current = HERE / "out" / "axenstax.apk"
    require(download.name == expected, "Download the arm64 APK for this version.")
    require(current.resolve(strict=True) == HERE / "out" / expected, "The APK alias points to another build.")
    require(check["ok"] is True and check["listed"] is True, "Check the existing listing first.")
    require(check["authorized"] is True and check["signer"] == check["proof"]["owner"],
            "The configured signer must own the existing listing.")
    expires = datetime.fromisoformat(check["proof"]["expires_at"])
    require(expires > datetime.now(timezone.utc), "The listing proof has expired.")
    require(check["published_version_code"] < code, "This build would repeat or downgrade a release.")
    require(not check["warnings"], "Review the publisher warnings.")
    apk = check["apk"]
    require(apk["app_id"] == "com.axenstax.game", "Unexpected app identifier.")
    require(apk["version_name"] == version and apk["version_code"] == code, "Unexpected Android version.")
    require(apk["certificate_hash"] == CERTIFICATE, "The Android signing certificate has changed.")
    sha = digest(download)
    require(sha == digest(current) == apk["hash"], "GitHub, the local APK and the publisher must agree.")
    return sha


if __name__ == "__main__":
    require(len(sys.argv) == 2, "Pass the APK downloaded from GitHub Releases.")
    try:
        manifest = tomllib.loads((ROOT / "game/engine/Cargo.toml").read_text())
        print(verify(json.load(sys.stdin), Path(sys.argv[1]), manifest["package"]["version"]))
    except (KeyError, TypeError, ValueError, OSError) as error:
        raise SystemExit(f"Could not verify the release ({type(error).__name__}).") from None
