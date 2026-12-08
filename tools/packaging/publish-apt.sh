#!/usr/bin/env bash
# Publish the built .deb to the Axe'n'Stax apt repository on GitHub Pages, so Linux Mint's
# Update Manager (and `apt upgrade`) offer each new version.
#
#   tools/packaging/publish-apt.sh 0.4.0
#
# The repository is the gh-pages branch, served at https://decented.github.io/axenstax/apt.
# It holds only the latest package; the branch is replaced on each publish so its history
# stays small. The signing key stays outside the repository, in
# ~/.local/opt/axenstax-apt/gnupg (override with AXENSTAX_APT_GNUPG).
set -euo pipefail
version=${1:?usage: tools/packaging/publish-apt.sh VERSION}
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
deb=$(find "$ROOT/tools/packaging/dist" -maxdepth 1 -name "axenstax-engine_${version}_amd64.deb" | head -1)
[ -n "$deb" ] || { echo "missing tools/packaging/dist/axenstax-engine_${version}_amd64.deb" >&2; exit 1; }
export GNUPGHOME=${AXENSTAX_APT_GNUPG:-$HOME/.local/opt/axenstax-apt/gnupg}
key=$(gpg --list-secret-keys --with-colons | awk -F: '/^fpr/{print $10; exit}')
[ -n "$key" ] || { echo "no signing key in $GNUPGHOME" >&2; exit 1; }
remote=$(git -C "$ROOT" remote get-url origin)

site=$(mktemp -d -p "$ROOT/build")
trap 'rm -rf "$site"' EXIT
apt=$site/apt
mkdir -p "$apt/pool/main" "$apt/dists/stable/main/binary-amd64"
cp "$deb" "$apt/pool/main/"
gpg --export "$key" > "$apt/axenstax.gpg"
(
    cd "$apt"
    apt-ftparchive packages pool > dists/stable/main/binary-amd64/Packages
    gzip -9kn dists/stable/main/binary-amd64/Packages
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin="Axe'n'Stax" \
        -o APT::FTPArchive::Release::Label="Axe'n'Stax" \
        -o APT::FTPArchive::Release::Suite=stable \
        -o APT::FTPArchive::Release::Codename=stable \
        -o APT::FTPArchive::Release::Architectures=amd64 \
        -o APT::FTPArchive::Release::Components=main \
        release dists/stable > dists/stable/Release
    gpg --batch --yes --local-user "$key" --clearsign -o dists/stable/InRelease dists/stable/Release
    gpg --batch --yes --local-user "$key" --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release
)
cat > "$site/index.html" <<'HTML'
<!DOCTYPE html>
<html lang="en"><meta charset="utf-8"><title>Axe'n'Stax apt repository</title>
<body style="font-family:sans-serif;max-width:46em;margin:2em auto;line-height:1.5">
<h1>Axe'n'Stax apt repository</h1>
<p>On Debian, Ubuntu or Linux Mint (64-bit), run this once. After that, new versions of
Axe'n'Stax arrive through your normal software updates.</p>
<pre style="background:#eee;padding:1em;white-space:pre-wrap">curl -fsSL https://decented.github.io/axenstax/apt/axenstax.gpg | sudo tee /usr/share/keyrings/axenstax.gpg > /dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/axenstax.gpg] https://decented.github.io/axenstax/apt stable main" | sudo tee /etc/apt/sources.list.d/axenstax.list
sudo apt update && sudo apt install axe-n-stax</pre>
<p><a href="https://github.com/decented/axenstax">Source and other downloads</a></p>
</body></html>
HTML
touch "$site/.nojekyll"
git -C "$site" init -q -b gh-pages
git -C "$site" add -A
git -C "$site" -c user.name="$(git -C "$ROOT" config user.name)" \
    -c user.email="$(git -C "$ROOT" config user.email)" commit -q -m "apt repository: axenstax $version"
git -C "$site" push -q --force "$remote" gh-pages
echo "published axenstax $version to the apt repository"
