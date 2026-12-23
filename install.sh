#!/bin/sh
# Installs the latest svhs release to ~/.local/bin, or to $SVHS_DIR.
set -eu

repo=junjunup/svhs
dir=${SVHS_DIR:-$HOME/.local/bin}

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) target=aarch64-apple-darwin ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Linux-x86_64) target=x86_64-unknown-linux-musl ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-musl ;;
  *) echo "no prebuilt svhs for $(uname -sm); try: cargo install --git https://github.com/$repo" >&2; exit 1 ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
file=svhs-$target.tar.gz
base=https://github.com/$repo/releases/latest/download
curl -fsSL -o "$tmp/$file" "$base/$file"
curl -fsSL -o "$tmp/SHA256SUMS" "$base/SHA256SUMS"
cd "$tmp"
if command -v sha256sum >/dev/null; then sum="sha256sum"; else sum="shasum -a 256"; fi
grep " $file\$" SHA256SUMS | $sum -c - >/dev/null || { echo "checksum mismatch, not installing" >&2; exit 1; }
tar -xzf "$file"
mkdir -p "$dir"
install -m 755 svhs "$dir/svhs"
echo "installed $("$dir/svhs" --version) to $dir"
case ":$PATH:" in *":$dir:"*) ;; *) echo "add $dir to your PATH to use it" ;; esac
