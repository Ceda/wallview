#!/bin/sh
. /tmp/cc2/common.sh
for name in chromium fifo cage; do
	pid=$(cat $D/$name.pid 2>/dev/null) && [ -n "$pid" ] && kill $pid 2>/dev/null
done
sleep 3
for name in chromium cage; do
	pid=$(cat $D/$name.pid 2>/dev/null) && [ -n "$pid" ] && kill -0 $pid 2>/dev/null && echo "$name $pid still running"
done
[ -f $D/saved-maxfreq ] && cat $D/saved-maxfreq > $FREQ
rm -f $D/*.pid
/etc/init.d/S99wallview-kiosk start
echo "kiosk start issued; max freq $(cat $FREQ)"
