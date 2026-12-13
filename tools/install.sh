#!/bin/sh
# 安装 wdiff 重写版的二进制与翻译文件。
#
# 用法：
#   PREFIX=/usr/local DESTDIR= PROFILE=release sh tools/install.sh
#
# 布局与 gettext 一致：
#   $PREFIX/bin/{wdiff,wdiff2,unify,mdiff}
#   $PREFIX/share/locale/<lang>/wdiff.ftl
#
# 编译期 LOCALEDIR 通过构建时的 WDIFF_LOCALEDIR 指定（option_env!），
# 运行时可用 WDIFF_LOCALEDIR 覆盖。

set -eu

PREFIX="${PREFIX:-/usr/local}"
DESTDIR="${DESTDIR:-}"
PROFILE="${PROFILE:-release}"

ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
BIN_SOURCE="$ROOT/target/$PROFILE"
BIN_TARGET="$DESTDIR$PREFIX/bin"
LOCALE_TARGET="$DESTDIR$PREFIX/share/locale"
MAN_TARGET="$DESTDIR$PREFIX/share/man/man1"

if [ ! -d "$BIN_SOURCE" ]; then
    echo "install.sh: build first: cargo build --$PROFILE" >&2
    exit 1
fi

mkdir -p "$BIN_TARGET" "$LOCALE_TARGET" "$MAN_TARGET"

for program in wdiff wdiff2 unify mdiff; do
    install -m 755 "$BIN_SOURCE/$program" "$BIN_TARGET/$program"
done

for directory in "$ROOT"/locales/*/; do
    language=$(basename -- "$directory")
    mkdir -p "$LOCALE_TARGET/$language"
    install -m 644 "$directory/wdiff.ftl" "$LOCALE_TARGET/$language/wdiff.ftl"
done

for page in "$ROOT"/man/*.1; do
    install -m 644 "$page" "$MAN_TARGET/"
done
