#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Looks for private details in the public copy, in every commit. Run it on the
# finished copy, before anything is pushed. Only reads. Needs git.
# Usage: scripts/publish-scan.sh <folder of the public copy>
#
# The names and addresses to look for are not in this file. They are in a file
# that never leaves this computer, one per line, readable only by its owner:
#   ~/.config/inkdock-publish/private-terms
# What was found is never printed, only where.
set -uo pipefail
# Lets report, at the end of a pipe, remember that something was found.
shopt -s lastpipe
# So that capitals with accents match too.
export LC_ALL=C.UTF-8
author=MechEng70
mail='@users\.noreply\.github\.com'
terms_file=${INKDOCK_PRIVATE_TERMS:-${XDG_CONFIG_HOME:-$HOME/.config}/inkdock-publish/private-terms}
# Files and folders that stay out of the public copy.
left_out='^(remove-dev-tools\.sh|tests/remove-dev-tools\.test\.sh|CLAUDE\.md|docs/beta-prep/.*|docs/(status|tasks|wbs|security-review|last-reply)\.md|docs/packages-before\.txt)$|(^|/)__pycache__/|\.pyc$'

stop() {
  echo "Not scanned: $1" >&2
  exit 2
}
copy=$(git -C "${1:-/nonexistent}" rev-parse --show-toplevel 2>/dev/null) || stop "give the folder of the public copy, a git repository"
[ -f "$terms_file" ] || stop "the list of private terms is missing: see the top of this script"
[ "$(stat -c '%u %a' "$terms_file")" = "$(id -u) 600" ] || stop "the list of private terms must be yours, with mode 600"
case $(realpath "$terms_file") in
  "$copy"/*) stop "the list of private terms is inside the public copy" ;;
esac
git -C "$copy" rev-parse --verify --quiet HEAD >/dev/null || stop "the public copy has no commit"

terms=$(mktemp) || stop "no temporary file"
trap 'rm -f "$terms"' EXIT
# An empty line would match everything.
# In another encoding the terms would match nothing, and that looks like a pass.
if ! iconv -f UTF-8 -t UTF-8 "$terms_file" >/dev/null 2>&1 || grep -qaP '\x00' "$terms_file"; then
  stop "the list of private terms must be saved as UTF-8"
fi
# Windows adds marks at the start of a file and at the end of each line.
sed -E '1s/^\xEF\xBB\xBF//; s/^[[:space:]]+//; s/[[:space:]]+$//' "$terms_file" | grep -a -vE '^(#|$)' >"$terms"
[ -s "$terms" ] || stop "the list of private terms is empty"

failed=0
# Reads places, one per line. Nothing means fine.
report() { # report <what is wrong>
  local found
  found=$(sort -u)
  if [ -z "$found" ]; then
    echo "ok    no $1"
    return
  fi
  failed=1
  echo "FAIL  $1:"
  while IFS= read -r place; do
    if grep -qiF -f "$terms" <<<"$place"; then place="(a name that holds a private term)"; fi
    echo "        $place"
  done <<<"$found"
}
# Without quotePath=off, git writes names with accents as numbers.
# "grep -q" stops reading at the first find. With pipefail that would look like
# no find at all in a long message, so the finds go to /dev/null instead.
in_copy() { git -C "$copy" -c core.quotePath=off "$@"; }
# Searches every file of every commit, also programs and pictures.
search() { # search <options for git grep>
  local commit status
  for commit in $(in_copy rev-list --all); do
    in_copy grep -a -l --full-name "$@" "$commit" -- .
    status=$?
    # 1 means nothing was found. Anything else must not look like a pass.
    [ "$status" -le 1 ] || echo "the search failed in $commit"
  done | sed -E 's/^[0-9a-f]{40,64}://'
}
paths() { in_copy log --all --root -m --name-only --format=; }

# Not only for files. The parts in brackets keep this script from finding itself.
personal='((?<![\w}])|-[IL]|/var|/sysroot|/host)/home/(?!me/)[A-Za-z0-9_]|claude --[r]esume|--org[= ]["'\'']?[A-Za-z0-9]'

search -i -F -f "$terms" | report "private term in a file"
paths | grep -a -iF -f "$terms" | report "private term in a file name"
in_copy log --all --format='%H%x09%an %ae %cn %ce' | grep -iF -f "$terms" | cut -f1 | report "private term in an author"
for commit in $(in_copy rev-list --all); do
  in_copy show -s --format=%B "$commit" | grep -iF -f "$terms" >/dev/null && echo "$commit"
done | report "private term in a commit message"
for ref in $(in_copy for-each-ref --format='%(refname)'); do
  in_copy for-each-ref --format='%(refname) %(taggername) %(taggeremail) %(contents)' "$ref" |
    grep -iF -f "$terms" >/dev/null && echo "$ref"
done | report "private term in a tag or branch"
in_copy log --all --format='%H%x09%an <%ae>%x09%cn <%ce>' |
  grep -vP "\t$author <[^>\t]*$mail>\t$author <[^>\t]*$mail>\$" | cut -f1 |
  report "commit by anyone but $author with a noreply address"
in_copy for-each-ref --format='%(objecttype)%09%(taggername) %(taggeremail)%09%(refname)' refs/tags |
  grep '^tag' | grep -vP "\t$author <[^>\t]*$mail>\t" | cut -f3 |
  report "tag by anyone but $author with a noreply address"
paths | LC_ALL=C grep -a -E "$left_out" | report "file that must stay private"
{ paths | grep -a '^"'; paths | LC_ALL=C.UTF-8 grep -a -v -x '.*'; } | report "file name with odd characters, which this scan cannot read"
search -P -e "$personal" |
  report "home folder, session ID or account name"
for commit in $(in_copy rev-list --all); do
  in_copy show -s --format=%B "$commit" | grep -P -e "$personal" >/dev/null && echo "$commit"
done | report "home folder, session ID or account name in a commit message"
for ref in $(in_copy for-each-ref --format='%(refname)'); do
  in_copy for-each-ref --format='%(contents)' "$ref" | grep -P -e "$personal" >/dev/null && echo "$ref"
done | report "home folder, session ID or account name in a tag"
search -P -e 'tEXt|zTXt|iTXt|eXIf|Exif\x00' -- | grep -iE '\.(png|jpe?g|webp)$' |
  report "picture with hidden text"
in_copy status --porcelain | cut -c4- | report "file that is not committed"

pictures=$(paths | LC_ALL=C grep -a -iE '\.(png|jpe?g|webp|gif|pdf|mp4|webm|zip|gz|xz)$' | sort -u)
if [ -n "$pictures" ]; then
  echo "LOOK  this scan cannot read pictures or packed files. Look at each one yourself:"
  while IFS= read -r place; do echo "        $place"; done <<<"$pictures"
fi
if [ "$failed" = 0 ]; then
  echo "Nothing private was found."
else
  echo "Do not publish this copy."
fi
exit "$failed"
