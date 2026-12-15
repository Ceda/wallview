D=/tmp/cc2
FREQ=/sys/devices/system/cpu/cpu0/cpufreq/scaling_max_freq
UIUID=1199
clock_sample() {
	t=$(date +%s)
	while [ "$(date +%s)" = "$t" ]; do :; done
	u=$(cut -d' ' -f1 /proc/uptime)
	n=$(date +%s)
	echo "clock $n $u"
}
