#!/bin/sh
set -eu

if [ "$#" -ne 2 ] || [ ! -d "$1/Contents/MacOS" ]; then
  echo '使い方: scripts/make-dmg.sh アプリ.app 出力.dmg' >&2
  exit 2
fi

app=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
output=$2
tmpdir=$(mktemp -d "${TMPDIR:-/tmp}/idobata-dmg.XXXXXX")
trap 'rm -rf "$tmpdir"' EXIT
trap 'exit 1' HUP INT TERM

mkdir "$tmpdir/staging"
ditto "$app" "$tmpdir/staging/$(basename "$app")"
ln -s /Applications "$tmpdir/staging/Applications"

# ファイルから直接作成するので、作業用イメージのマウントは不要。
hdiutil makehybrid -hfs -hfs-volume-name 'Idobata Presenter' \
  -o "$tmpdir/hybrid.dmg" "$tmpdir/staging"
hdiutil convert "$tmpdir/hybrid.dmg" -format UDZO -o "$tmpdir/presenter.dmg"
hdiutil verify "$tmpdir/presenter.dmg"

mkdir -p "$(dirname "$output")"
mv -f "$tmpdir/presenter.dmg" "$output"
