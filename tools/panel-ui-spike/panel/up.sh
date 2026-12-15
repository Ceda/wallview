#!/bin/sh
. /tmp/cc2/common.sh
URL=${1:?url}
CAGE=${CAGE:-/usr/bin/cage}
mkdir -p $D/out $D/run $D/profile
chmod 0711 $D $D/run
chown 1100:1100 $D/profile
chmod a+rx $D/wallview-ui $D/flipmon $D/touchplay 2>/dev/null
[ -f $D/saved-maxfreq ] || cat $FREQ > $D/saved-maxfreq
echo 816000 > $FREQ
/etc/init.d/S99wallview-kiosk stop
sleep 2
XDG_RUNTIME_DIR=$D/run WLR_DRM_DEVICES=/dev/dri/by-path/platform-display-subsystem-card CAGE_UI_UID=$UIUID $CAGE > $D/out/cage.log 2>&1 &
echo $! > $D/cage.pid
n=0
while [ ! -S $D/run/wayland-0 ] && [ $n -lt 50 ]; do sleep 0.1; n=$((n+1)); done
chmod 0666 $D/run/wayland-0
$D/chromium.sh "$URL"
echo "cage $(cat $D/cage.pid)"
