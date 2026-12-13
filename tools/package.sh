#!/bin/sh
# 生成发行 tar 归档（不含源码，仅安装布局）。
#
# 用法：
#   PROFILE=release DIST=/tmp/dist sh tools/package.sh
#
# 产物：<DIST>/wdiff-<version>.tar.gz

set -eu

VERSION=1.2.3
PROFILE="${PROFILE:-release}"
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
DIST="${DIST:-$ROOT/target/dist}"
STAGE="$DIST/wdiff-$VERSION"
BIN_SOURCE="$ROOT/target/$PROFILE"

if [ ! -d "$BIN_SOURCE" ]; then
    echo "package.sh: build first: cargo build --$PROFILE" >&2
    exit 1
fi

rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/share/man/man1" "$STAGE/share/locale"

for program in wdiff wdiff2 unify mdiff; do
    install -m 755 "$BIN_SOURCE/$program" "$STAGE/bin/$program"
done

for directory in "$ROOT"/locales/*/; do
    language=$(basename -- "$directory")
    mkdir -p "$STAGE/share/locale/$language"
    install -m 644 "$directory/wdiff.ftl" "$STAGE/share/locale/$language/wdiff.ftl"
done

for page in "$ROOT"/man/*.1; do
    install -m 644 "$page" "$STAGE/share/man/man1/"
done

install -m 644 "$ROOT/LICENSE" "$STAGE/LICENSE"

tar -C "$DIST" -czf "$DIST/wdiff-$VERSION.tar.gz" "wdiff-$VERSION"
echo "$DIST/wdiff-$VERSION.tar.gz"
