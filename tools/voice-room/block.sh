#!/bin/bash
set -u

usage() {
	cat >&2 <<USAGE
usage: WALLVIEW_PANEL=root@PANEL $0 [--rec DIR] [--signals DIR] [--loop FILE] [--loop-lead SECONDS] [--pro] NAME SECONDS DELAY FILE...
Records the panel's microphones (and with --pro the codec loopback) for SECONDS while this Mac plays the
signals in DIR/FILE one after the other, starting DELAY seconds after the recording starts.
  --loop FILE         plays FILE over and over from the start until the last FILE has finished
  --loop-lead SECONDS waits this long after starting the loop before the first FILE
USAGE
	exit 2
}

rec_dir=rec
signals_dir=signals
loop=""
loop_lead=0
pro=""
while [ $# -gt 0 ]; do
	case "$1" in
	--rec) [ $# -ge 2 ] || usage; rec_dir=$2; shift 2 ;;
	--signals) [ $# -ge 2 ] || usage; signals_dir=$2; shift 2 ;;
	--loop) [ $# -ge 2 ] || usage; loop=$2; shift 2 ;;
	--loop-lead) [ $# -ge 2 ] || usage; loop_lead=$2; shift 2 ;;
	--pro) pro=1; shift ;;
	--) shift; break ;;
	-*) usage ;;
	*) break ;;
	esac
done
[ $# -ge 4 ] || usage
[ -n "${WALLVIEW_PANEL:-}" ] || { echo "WALLVIEW_PANEL is not set" >&2; exit 2; }
name=$1
seconds=$2
delay=$3
shift 3

panel() {
	ssh -o BatchMode=yes -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=10 -o IPQoS=none "$WALLVIEW_PANEL" "$@"
}

now() {
	python3 -c 'import time; print(time.time())'
}

mkdir -p "$rec_dir"
now > "$rec_dir/$name.t0"
: > "$rec_dir/$name.play"

panel "arecord -q -D hw:CARD=PDM,DEV=0 -t raw -f S32_LE -r 16000 -c 4 -F 32000 -B 256000 -d $seconds" > "$rec_dir/$name.pdm.raw" 2> "$rec_dir/$name.pdm.err" &
rec=$!
if [ -n "$pro" ]; then
	panel "arecord -q -D hw:CARD=Pro,DEV=0 -t raw -f S16_LE -r 48000 -c 2 -d $seconds" > "$rec_dir/$name.pro.raw" 2> "$rec_dir/$name.pro.err" &
	rec_pro=$!
fi

sleep "$delay"

loop_pid=""
if [ -n "$loop" ]; then
	( while :; do afplay "$signals_dir/$loop"; done ) &
	loop_pid=$!
	echo "$loop_pid" > "$rec_dir/$name.loop.pid"
	sleep "$loop_lead"
fi

for file in "$@"; do
	now >> "$rec_dir/$name.play"
	echo "$file" >> "$rec_dir/$name.play"
	afplay "$signals_dir/$file" &
	echo $! > "$rec_dir/$name.afplay.pid"
	wait $!
done

wait "$rec"
[ -n "$pro" ] && wait "$rec_pro"
if [ -n "$loop_pid" ]; then
	pkill -P "$loop_pid" afplay
	kill "$loop_pid"
fi
ls -l "$rec_dir/$name".*.raw | awk '{print $5, $9}'
cat "$rec_dir/$name".*.err 2>/dev/null | head -3
