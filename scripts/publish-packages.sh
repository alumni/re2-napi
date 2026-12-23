#!/bin/sh
# Publishes all packages in a directory: `re2-napi` last, when all that it needs is there. It
# skips what is on npm already, so it can run again after a failure.
#
# Run: scripts/publish-packages.sh <directory>
set -eu
cd "$1"

for file in ./re2-napi-[a-z]*.tgz ./re2-napi-[0-9]*.tgz; do
    id=$(tar -xzOf "$file" package/package.json | node -p '
        const {name, version} = JSON.parse(fs.readFileSync(0, "utf8")); `${name}@${version}`')
    if [ -n "$(npm view "$id" version 2>/dev/null)" ]; then
        echo "$id is on npm already"
    else
        npm publish "$file"
    fi
done
