#!/bin/sh
. /tmp/cc2/common.sh
NAME=${1:?name}
TRACE=${2:?trace}
SECS=${3:?seconds}
OUT=$D/out/$NAME
rm -rf $OUT
mkdir -p $OUT
CAGE_PID=$(cat $D/cage.pid)
export XDG_RUNTIME_DIR=$D/run WAYLAND_DISPLAY=$D/run/wayland-0
{ clock_sample; clock_sample; clock_sample; } > $OUT/clock-before
dmesg | grep -cE 'flip_done timed out|commit wait timed out' > $OUT/drm-before
cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq > $OUT/freq
FLIPMON_TIMES=1 $D/flipmon $((SECS + 4)) > $OUT/flipmon.json 2> $OUT/flip.log &
FM=$!
sleep 0.5
SHEET_CAGE_PID=$CAGE_PID $D/wallview-ui spike-sheet $UIUID ${PLACEMENT:-full} touch $SECS > $OUT/sheet.log 2> $OUT/sheet.err &
SH=$!
sleep 1.5
$D/wallview-ui spike-replay $TRACE > $OUT/replay.log 2> $OUT/replay.err
wait $SH
wait $FM
{ clock_sample; clock_sample; clock_sample; } > $OUT/clock-after
dmesg | grep -cE 'flip_done timed out|commit wait timed out' > $OUT/drm-after
cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq >> $OUT/freq
echo "done $NAME"
