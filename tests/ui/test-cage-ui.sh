#!/bin/sh
set -eu

usage() {
	echo "usage: sudo $0 BUILDROOT_TARGET_WITH_PATCHED_CAGE WALLVIEW_UI_STATIC FONTS" >&2
	echo "       sudo $0 views BUILDROOT_TARGET_WITH_TEST_CAGE CAGE_PROBE" >&2
	exit 2
}

[ $# -eq 3 ] || usage
[ "$(id -u)" = 0 ] || { echo "run as root" >&2; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
exec unshare -m --propagation private python3 "$HERE/cage_ui.py" "$@"
