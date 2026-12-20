#!/bin/sh
# Prints the AppStream metadata with its <releases> filled in from the changelog: one <release>
# per "## [X.Y.Z] - YYYY-MM-DD" heading, newest first (the changelog's order), linking to the
# release on GitHub. Runs inside the Flatpak build, so it is plain POSIX sh and awk.
#
# Usage: tools/flatpak/metainfo.sh <CHANGELOG.md> <metainfo template> > out.metainfo.xml
set -eu
changelog="${1:?usage: metainfo.sh <CHANGELOG.md> <template>}"
template="${2:?usage: metainfo.sh <CHANGELOG.md> <template>}"
releases="$(awk '
  /^## \[[0-9]+\.[0-9]+\.[0-9]+[^]]*\] - [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]/ {
    v = $2; gsub(/[][]/, "", v); d = $4
    type = (v ~ /-/) ? " type=\"development\"" : ""
    printf "    <release version=\"%s\" date=\"%s\"%s>\n", v, d, type
    printf "      <url type=\"details\">https://github.com/devicedaw/device/releases/tag/v%s</url>\n", v
    printf "    </release>\n"
  }' "$changelog")"
[ -n "$releases" ] || { echo "metainfo.sh: no released versions in $changelog" >&2; exit 1; }
grep -q '<!-- releases -->' "$template" || { echo "metainfo.sh: no <!-- releases --> line in $template" >&2; exit 1; }
printf '%s\n' "$releases" > "${TMPDIR:-/tmp}/device-metainfo-releases.$$"
awk -v f="${TMPDIR:-/tmp}/device-metainfo-releases.$$" '
  /<!-- releases -->/ { while ((getline line < f) > 0) print line; next }
  { print }' "$template"
rm -f "${TMPDIR:-/tmp}/device-metainfo-releases.$$"
