#!/bin/sh
set -eu
BIN=${1:?usage: sheet-headless.sh WALLVIEW_UI_BINARY [cycles]}
CYCLES=${2:-2}
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
mkdir -m 700 "$D/run"
export XDG_RUNTIME_DIR=$D/run WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
cat > "$D/inner.sh" <<EOS
$BIN spike-browser - $((CYCLES * 6 + 6)) > $D/browser.log 2>&1 &
sleep 1
SHEET_CAGE_PID=\$PPID $BIN spike-sheet - full script $CYCLES > $D/sheet.log 2> $D/sheet.err
wait
EOS
timeout 120 cage -- sh "$D/inner.sh" > "$D/cage.log" 2>&1
fail() {
	echo "FAIL $1" >&2
	exit 1
}
count() {
	grep -c "$1" "$D/sheet.log" || true
}
[ "$(count ' note opened')" -eq "$CYCLES" ] || fail "opened $(count ' note opened') of $CYCLES"
[ "$(count ' note closed')" -eq $((CYCLES * 2)) ] || fail "closed $(count ' note closed') of $((CYCLES * 2))"
[ "$(count ' note sliderstarted')" -eq "$CYCLES" ] || fail "slider drags"
[ "$(count ' frame-timeout')" -eq 0 ] || fail "frame callbacks missing"
[ "$(count ' discarded')" -eq 0 ] || fail "discarded frames"
[ "$(count ' commit ')" -ge $((CYCLES * 60)) ] || fail "too few commits"
[ "$(count ' presented ')" -eq "$(count ' commit ')" ] || fail "commits without presentation"
grep -q ' done$' "$D/sheet.log" || fail "client did not finish"
echo "ok: $(count ' commit ') commits, $CYCLES cycles"
