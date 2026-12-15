#!/bin/sh

overlay=$(cd "$(dirname "$0")/../../buildroot/board/wallview/rootfs-overlay" && pwd)
export WALLVIEW_STORAGE_LIB=$overlay/usr/lib/wallview/storage
work=$(mktemp -d) || exit 1
trap 'rm -rf "$work"' EXIT
export WALLVIEW_HEALTH_ROOT=$work PATH=$work:$PATH
sed '/^command=\${1:-}/,$d' "$overlay/usr/sbin/wallview-health" > "$work/health"
. "$work/health"
mkdir -p "$DATA" "$STATE" "$ROOT/proc" || exit 1
cat > "$work/fsync" <<'SYNC'
#!/bin/sh
[ ! -e "$WALLVIEW_HEALTH_ROOT/full" ]
SYNC
chmod +x "$work/fsync"
fail() { echo "FAIL $*" >&2; exit 1; }
probe() {
	shift 2
	"$@"
}
guard_pids() { return 0; }
transition() { return 0; }
announce() { :; }
get() { VALUE=$(cat "$work/$1" 2>/dev/null); }
put() { echo "$2" > "$work/$1"; }
drop() { rm -f "$work/$1"; }
agent_age() { AGENT_AGE=100; }
chromium_configured() { return 1; }
WIFI=ok
ENGINE=webkit
BROWSER_UP=yes
STALE=no
DRM_STUCK=no
HUNG=no
DRY_RUN=yes
MANUAL=0
touch "$BOOT_COMPLETE"
echo "250.00 0.00" > "$ROOT/proc/uptime"
healthy() {
	echo /dev/loop1 > "$STORAGE_READY"
	echo "/dev/loop1 /data ext4 rw 0 0" > "$ROOT/proc/mounts"
	rm -f "$STORAGE_FAILED" "$work/full" "$work/validated"
}
for fault in missing absent ro full failed replaced; do
	healthy
	rm -f "$work/trial_since"
	NOW=100
	judge_trial
	[ -f "$work/trial_since" ] || fail "healthy probe $STORAGE_WHY"
	case $fault in
	missing) rm "$STORAGE_READY" ;;
	absent) : > "$ROOT/proc/mounts" ;;
	ro) echo "/dev/loop1 /data ext4 ro 0 0" > "$ROOT/proc/mounts" ;;
	full) touch "$work/full" ;;
	failed) echo read > "$STORAGE_FAILED" ;;
	replaced) echo "/dev/loop2 /data ext4 rw 0 0" > "$ROOT/proc/mounts" ;;
	esac
	NOW=160
	judge_trial
	[ ! -e "$work/trial_since" ] && [ ! -e "$work/validated" ] || fail "$fault accepted"
	healthy
	NOW=190
	judge_trial
	NOW=220
	judge_trial
	[ ! -e "$work/validated" ] || fail "$fault did not reset the interval"
	NOW=250
	judge_trial
	[ -e "$work/validated" ] || fail "$fault did not recover"
done
healthy
rm -f "$work/trial_since"
NOW=100
judge_trial
probe() {
	shift 2
	"$@" || return 1
	echo "/dev/loop1 /data ext4 ro 0 0" > "$ROOT/proc/mounts"
}
NOW=160
judge_trial
[ ! -e "$work/validated" ] && [ ! -e "$work/trial_since" ] || fail "read-only at mark-good"
probe() { shift 2; "$@"; }
healthy
echo "600.00 0.00" > "$ROOT/proc/uptime"
mark_good
[ ! -e "$work/validated" ] || fail "trial deadline missed"
WIFI=slow
echo read > "$STORAGE_FAILED"
trial_failing || fail "failed plus ready"
case $TRIAL_WHY in
*"storage failed (read), Wi-Fi slow"*) ;;
*) fail "lost reasons $TRIAL_WHY" ;;
esac
healthy
ENGINE=chromium
echo /dev/mmcblk0p9 > "$USERDATA_READY"
echo "/dev/mmcblk0p9 /userdata ext4 ro 0 0" >> "$ROOT/proc/mounts"
storage_failing || fail "accepted read-only profile"
for reason in fsck read data flag format; do
	echo "$reason" > "$USERDATA_FAILED"
	userdata_unavailable || fail "$reason blocked WebKit"
done
for reason in foreign restart partition mount mountpoint unknown; do
	echo "$reason" > "$USERDATA_FAILED"
	userdata_unavailable && fail "$reason accepted WebKit"
done
echo "Trial storage checks passed"
