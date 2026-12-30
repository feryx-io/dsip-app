#!/usr/bin/env bash
# The macOS disk image from a release build: DSIP.app beside a link to Applications, to drag across.
#
#   packaging/macos.sh <label> <DSIP.app> <out dir>
set -euo pipefail
umask 022

label=$1 app=$2 out=$3
mkdir -p "$out"
stage=$(mktemp -d)/DSIP
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
# hdiutil says "Resource busy" now and then on GitHub's machines, while something else still looks at the files
for try in 1 2 3 4 5; do
  hdiutil create -volname "DSIP" -srcfolder "$stage" -ov -format UDZO "$out/DSIP-${label}-macos.dmg" && break
  [ "$try" -lt 5 ] || exit 1
  sleep $((try * 10))
done
ls -l "$out"
