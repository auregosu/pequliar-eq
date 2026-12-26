#!/usr/bin/env bash
# Copyright (C) 2026 The Pequliar EQ contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Publishes the folder `manual` as the wiki on GitHub. This replaces what is there, so change
# the pages in `manual`, and not on GitHub.
#
# GitHub only makes a wiki once it has a page. So before the first time, click "Create the
# first page" in the tab "Wiki" of the repository, and save it. It doesn't matter what it says.
set -euo pipefail
cd "$(dirname "$0")/.."

address=https://github.com/auregosu/pequliar-eq/wiki
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
origin=$(git remote get-url origin)

wiki=$(mktemp -d)
trap 'rm -rf "$wiki"' EXIT
# A wiki is a repository of its own, beside the one it belongs to.
git clone --quiet "${origin%.git}.wiki.git" "$wiki"

git -C "$wiki" rm -r --quiet --ignore-unmatch .
cp -r manual/images "$wiki"
for page in manual/*.md; do
    # In a wiki, a link to another page needs the full address, without ".md".
    sed -E "s|\]\(([A-Za-z-]+)\.md\)|](${address}/\1)|g" "$page" > "$wiki/$(basename "$page")"
done

git -C "$wiki" add --all
if git -C "$wiki" diff --cached --quiet; then
    echo "The wiki is already up to date."
else
    git -C "$wiki" commit --quiet --message "Manual for version $version"
    git -C "$wiki" push --quiet
    echo "Published: $address"
fi
