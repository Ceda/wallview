#!/bin/sh
. /tmp/cc2/common.sh
URL=${1:?url}
shift
if [ -f $D/chromium.pid ]; then
	kill $(cat $D/chromium.pid) 2>/dev/null
	n=0
	while kill -0 $(cat $D/chromium.pid) 2>/dev/null && [ $n -lt 100 ]; do sleep 0.1; n=$((n+1)); done
	rm -f $D/chromium.pid
fi
[ -p $D/fifo ] || mkfifo $D/fifo
if [ ! -f $D/fifo.pid ] || ! kill -0 $(cat $D/fifo.pid) 2>/dev/null; then
	sleep 100000 3<>$D/fifo &
	echo $! > $D/fifo.pid
fi
EXTRA=
for a in "$@"; do EXTRA="$EXTRA --extra $a"; done
XDG_RUNTIME_DIR=$D/run wallview-kiosk launch --tree /usr/lib/wallview/chromium --profile $D/profile --url "$URL" --wayland $D/run/wayland-0 --render-node /dev/dri/renderD128 --language cs --fresh --extra --disable-gpu-sandbox $EXTRA 3<>$D/fifo 4>/dev/null > $D/out/chromium.log 2>&1 &
echo $! > $D/chromium.pid
echo "chromium $(cat $D/chromium.pid)"
