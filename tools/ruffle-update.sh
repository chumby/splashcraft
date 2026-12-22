#!/bin/bash
# Brings a newer Ruffle into third_party/ruffle, keeping SplashCraft's changes to it.
#
#   tools/ruffle-update.sh <ruffle checkout> <commit>    e.g. ~/ruffle origin/master
#   tools/ruffle-update.sh --diff <ruffle checkout>      what differs from upstream, as a patch
#
# third_party/ruffle holds the parts of Ruffle SplashCraft is built from (KEEP and DROP
# below), without its history, tests, web and desktop players; UPSTREAM there names the commit
# they come from. The update is a three-way merge: that commit, our folder, the new commit.
# Conflicts are left in the files with the usual markers, and listed. Afterwards: build, run
# the tests, and Ruffle's own tests in a full checkout if its code was changed.
set -euo pipefail

KEEP=(.gitattributes Cargo.toml LICENSE.md README.md rustfmt.toml core flv render swf tools/asc video wstr)
DROP=(render/canvas render/webgl render/pixel_bender/assembly_tests video/external)

diff_only=0
[ "${1:-}" = --diff ] && { diff_only=1; shift; }
from=$(cd "${1:?a Ruffle checkout (see the top of this file)}" && pwd)
here=$(cd "$(dirname "$0")/.." && pwd)/third_party/ruffle
base=$(cat "$here/UPSTREAM")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
work=$tmp/work
mkdir "$work"
g() { git -C "$work" -c user.name=update -c user.email=update@localhost -c core.autocrlf=false "$@"; }
clear_work() { find "$work" -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +; }
# The parts kept of commit $1.
export_upstream() {
    clear_work
    git -C "$from" archive "$1" -- "${KEEP[@]}" | tar xf - -C "$work"
    (cd "$work" && rm -rf "${DROP[@]}")
}
commit() { g add -Af . && g commit -q --allow-empty -m "$1"; }

g init -q -b upstream
export_upstream "$base"; commit "Ruffle $base"
g checkout -q -b ours
clear_work
(cd "$here" && tar cf - --exclude=./UPSTREAM --exclude=./SPLASHCRAFT.md --exclude=./patches .) | tar xf - -C "$work"
commit "SplashCraft's"
if [ $diff_only = 1 ]; then g diff upstream ours; exit; fi

new=$(git -C "$from" rev-parse "${2:?the commit to update to}^{commit}")
g checkout -q upstream
export_upstream "$new"; commit "Ruffle $new"
g checkout -q ours
ok=1
g merge -q --no-edit upstream || ok=0
conflicts=$(g diff --name-only --diff-filter=U)
# Into the folder: files gone upstream go here too.
rsync -a --delete --exclude=/.git --exclude=/UPSTREAM --exclude=/SPLASHCRAFT.md --exclude=/patches "$work/" "$here/"
echo "$new" > "$here/UPSTREAM"
if [ $ok = 1 ]; then
    echo "third_party/ruffle is at $new"
else
    echo "third_party/ruffle is at $new, with conflicts to settle in:"
    echo "$conflicts"
    exit 1
fi
