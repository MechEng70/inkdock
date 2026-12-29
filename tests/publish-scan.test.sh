#!/bin/bash
# Copyright (C) 2026 MechEng70
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Tests scripts/publish-scan.sh with made-up names in throwaway repositories.
set -u
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export HOME=$work GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
export INKDOCK_PRIVATE_TERMS=$work/terms
failures=0
check() { # check <what> <wanted> <got>
  if [ "$2" = "$3" ]; then
    echo "ok    $1"
  else
    echo "FAIL  $1: wanted $2, got $3"
    failures=1
  fi
}
name() { # name <author> <address>
  export GIT_AUTHOR_NAME=$1 GIT_AUTHOR_EMAIL=$2 GIT_COMMITTER_NAME=$1 GIT_COMMITTER_EMAIL=$2
}
fresh() {
  rm -rf "$work/copy"
  git init -q "$work/copy"
  name MechEng70 1+MechEng70@users.noreply.github.com
  echo hello >"$work/copy/a.txt"
  save
}
save() { git -C "$work/copy" add -A && git -C "$work/copy" commit -q --allow-empty -m "${1:-Change}"; }
scan() { out=$("$here/scripts/publish-scan.sh" "$work/copy" 2>&1); code=$?; }
finds() { # finds <what> <text in the report>
  scan
  check "$1" "1 1" "$code $(grep -c "^FAIL  $2" <<<"$out")"
  check "  and does not print it" 0 "$(grep -ciE 'quimby|zoë|pat@example' <<<"$out")"
}

printf '# made up\n\nPat Quimby\nQuimby\nZoë\npat@example.org\n' >"$INKDOCK_PRIVATE_TERMS"
chmod 600 "$INKDOCK_PRIVATE_TERMS"
fresh
scan
check "a clean copy passes" 0 "$code"

echo "by pat QUIMBY" >"$work/copy/b.txt" && save
finds "a name in a file" "private term in a file:"
rm "$work/copy/b.txt" && save
finds "a name in an older commit" "private term in a file:"
fresh
printf '\0\1Quimby\0' >"$work/copy/program.bin" && save
finds "a name in a program" "private term in a file:"
fresh
touch "$work/copy/quimby.txt" && save
finds "a name in a file name" "private term in a file name"
fresh
save "Thanks to pat@example.org"
finds "an address in a commit message" "private term in a commit message"
fresh
name "Pat Quimby" pat@example.org && save
finds "a name as the author" "private term in an author"
fresh
name MechEng70 someone@example.net && save
finds "an address that is not noreply" "commit by anyone but"
fresh
name "Pat Quimby" pat@example.org && git -C "$work/copy" tag -a v1 -m x
finds "a name on a tag" "private term in a tag"
fresh
mkdir -p "$work/copy/docs/beta-prep" "$work/copy/tests/__pycache__"
touch "$work/copy/CLAUDE.md" "$work/copy/docs/status.md" "$work/copy/docs/design.md"
touch "$work/copy/docs/beta-prep/x.md" "$work/copy/docs/last-reply.md" "$work/copy/remove-dev-tools.sh" "$work/copy/tests/__pycache__/x.pyc" && save
finds "files that stay private" "file that must stay private"
check "  all six, and not design.md" "6 0" \
  "$(grep -cE 'x\.md|remove-dev-tools|x\.pyc|CLAUDE|status|last-reply' <<<"$out") $(grep -c design <<<"$out")"
fresh
touch "$work/copy/Zoë.txt" && save
finds "a name in a file name with an accent" "private term in a file name"
fresh
mkdir -p "$work/copy/docs/beta-prep"
touch "$work/copy/docs/beta-prep/é.md" "$work/copy/é.png" && save
finds "a private file with an accent" "file that must stay private"
check "  and asks to look at such a picture" 1 "$(grep -c 'é\.png' <<<"$out")"
fresh
printf 'x' >"$work/copy/$(printf 'quim"by.txt')" && save
finds "a file name that git writes in quotes" "file name with odd characters"
fresh
echo "cd /var/ho""me/someone/work" >"$work/copy/c.txt" && save
finds "a home folder on an image-based system" "home folder"
fresh
echo "gcc -I/ho""me/someone/include" >"$work/copy/c.txt" && save
finds "a home folder in a build command" "home folder"
fresh
printf '\0\220/ho""me/someone/x.rs' | tr -d '"' >"$work/copy/program.bin" && save
finds "a home folder in a program, after an odd byte" "home folder"
fresh
echo "by ZOË" >"$work/copy/b.txt" && save
export LC_ALL=C
finds "an accent, also in a plain terminal" "private term in a file:"
unset LC_ALL
fresh
save "Built in /ho""me/someone/work"
finds "a home folder in a commit message" "home folder, session ID or account name in a commit message"
fresh
git -C "$work/copy" tag -a v1 -m "run cla""ude --resume 1"
finds "a session ID in a tag" "home folder, session ID or account name in a tag"
long=$(head -c 400000 /dev/zero | tr '\0' x | fold -w 100)
fresh
printf '%s\n' "by Quimby in /ho""me/someone" "$long" | git -C "$work/copy" commit -q --allow-empty -F -
finds "a name at the start of a long message" "private term in a commit message"
check "  and the home folder there" 1 "$(grep -c '^FAIL  home folder.* commit message' <<<"$out")"
fresh
printf '%s\n' "by Quimby in /ho""me/someone" "$long" | git -C "$work/copy" tag -a v1 -F -
finds "a name at the start of a long tag" "private term in a tag"
check "  and the home folder there" 1 "$(grep -c '^FAIL  home folder.* tag' <<<"$out")"
fresh
mkdir -p "$work/copy/docs/beta-prep"
touch "$work/copy/docs/beta-prep/$(printf 'x\351.md')" && save
finds "a private file that is not UTF-8" "file that must stay private"
finds "  and says that it can't read the name" "file name with odd characters"
fresh
cp "$INKDOCK_PRIVATE_TERMS" "$work/terms.lf"
printf '\357\273\277 Quimby \r\n' >"$INKDOCK_PRIVATE_TERMS"
save "by Quimby"
finds "a name, with a list saved on Windows" "private term in a commit message"
cp "$work/terms.lf" "$INKDOCK_PRIVATE_TERMS"
fresh
echo "cd /ho""me/Someone/work" >"$work/copy/c.txt" && save
finds "a home folder" "home folder"
fresh
printf '\x89PNG....tEXtAuthor' >"$work/copy/p.png" && save
finds "hidden text in a picture" "picture with hidden text"
check "  and asks to look at it" 1 "$(grep -c '^LOOK' <<<"$out")"
fresh
echo new >"$work/copy/d.txt"
finds "a file that is not committed" "file that is not committed"

fresh
chmod 644 "$INKDOCK_PRIVATE_TERMS"
scan
check "refuses a list that others can read" 2 "$code"
chmod 600 "$INKDOCK_PRIVATE_TERMS"
printf 'Q\0u\0i\0m\0b\0y\0\n\0' >"$INKDOCK_PRIVATE_TERMS"
scan
check "refuses a list in UTF-16" 2 "$code"
printf 'Quimby\nZo\353\n' >"$INKDOCK_PRIVATE_TERMS"
scan
check "refuses a list in another old encoding" 2 "$code"
echo "# nothing" >"$INKDOCK_PRIVATE_TERMS"
scan
check "refuses an empty list" 2 "$code"
rm "$INKDOCK_PRIVATE_TERMS"
scan
check "refuses to run without the list" 2 "$code"
exit "$failures"
