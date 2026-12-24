#!/bin/bash
# Builds the partition images that turn a stock NSPanel Pro 86 into an A/B WallView panel, and starts the result
# with the loader of its own recovery image (kexec and reboot stubbed). Works on an image file, never on a panel.
# Needs root, loop devices and busybox; run it in the build VM or a privileged container.
set -euo pipefail

SLOT_IMAGE=$(realpath "${1:?usage: provision-images.sh <wallview-slot.img> <version> <out dir>}")
VERSION=${2:?version}
mkdir -p "${3:?out dir}"
OUT=$(realpath "$3")
WALLVIEW=$(cd "$(dirname "$0")/.." && pwd)
BUSYBOX=$(command -v busybox)
DISK_SECTORS=15269888
BOOT_AREA=$((64 * 1024 * 1024))
SLOT_LIMIT=$((1024 * 1024 * 1024))
LAYOUT=$(sed -n '/^LAYOUT="/,/"$/p' "$WALLVIEW/tools/test-loader-no-slot.sh" | sed 's/^LAYOUT="//; s/"$//')
[ "$(printf '%s\n' "$LAYOUT" | wc -l)" -eq 20 ] || { echo "the stock layout was not found" >&2; exit 1; }

work=$(mktemp -d -p /var/tmp)
loop=""
cleanup() {
	set +e
	[ -z "$loop" ] || losetup -d "$loop"
	rm -rf "$work"
}
trap cleanup EXIT
fail() { echo "FAIL $*" >&2; exit 1; }
ok() { echo "ok   $*"; }

for name in misc recovery cache backup system metadata stback; do
	! grep -qsx "PARTNAME=$name" /sys/class/block/*/uevent || fail "a block device with PARTNAME=$name already exists here"
done

truncate -s $((DISK_SECTORS * 512)) "$work/disk.img"
{
	echo "label: gpt"
	echo "first-lba: 64"
	while read -r name start size; do echo "start=$start, size=$size, name=$name"; done <<< "$LAYOUT"
} | sfdisk -q "$work/disk.img"
loop=$(losetup -f --show -P "$work/disk.img")
for uevent in /sys/class/block/"$(basename "$loop")"p*/uevent; do
	node=/dev/$(sed -n 's/^DEVNAME=//p' "$uevent")
	[ -b "$node" ] || mknod "$node" b "$(sed -n 's/^MAJOR=//p' "$uevent")" "$(sed -n 's/^MINOR=//p' "$uevent")"
done
part() { echo "/dev/$(sed -n 's/^DEVNAME=//p' "$(grep -lx "PARTNAME=$1" /sys/class/block/"$(basename "$loop")"p*/uevent)")"; }
ok "stock partition table"

python3 -I - "$SLOT_IMAGE" "$work" <<'PY'
import struct
import sys

source, work = sys.argv[1:]
with open(source, "rb") as image:
    header = image.read(2048)
    assert header[:8] == b"ANDROID!", "the slot image does not start with a boot image"
    kernel, _, ramdisk, _, second, _, _, page = struct.unpack("<8I", header[8:40])
    assert page == 2048, "page size is not 2048"
    pages = lambda size: (size + page - 1) // page * page
    image.seek(0)
    boot = image.read(page + pages(kernel) + pages(ramdisk) + pages(second))
    image.seek(64 * 1024 * 1024 + 1024)
    assert image.read(4) == b"\xe2\xe1\xf5\xe0", "no EROFS at 64 MiB"
open(f"{work}/boot.img", "wb").write(boot)
open(f"{work}/cmdline", "w").write(header[64:576].split(b"\0")[0].decode())
PY
[ "$(stat -c %s "$work/boot.img")" -le "$BOOT_AREA" ] || fail "the boot image is larger than 64 MiB"
[ "$(stat -c %s "$SLOT_IMAGE")" -le "$SLOT_LIMIT" ] || fail "the slot image is larger than 1 GiB"
cmdline=$(cat "$work/cmdline")
ok "slot image: boot image $(stat -c %s "$work/boot.img") bytes, EROFS at 64 MiB"

put() { dd if="$1" of="$(part "$2")" bs=4M conv=fsync status=none; }
put "$SLOT_IMAGE" stback
put "$SLOT_IMAGE" system
put "$work/boot.img" recovery
put "$work/boot.img" backup

# The state tool finds the slot it runs from on the kernel command line; a good slot A may write its own boot copy.
cc -O2 -s -static -Wall -Wextra -Werror -o "$work/wallview-state" "$WALLVIEW/initramfs/state/wallview-state.c"
echo "rauc.slot=A $cmdline wallview.slot=primary" > "$work/proc-cmdline"
state() {
	unshare -m sh -c 'mount --bind "$1" /proc/cmdline && shift && exec "$@"' sh "$work/proc-cmdline" "$work/wallview-state" "$@"
}
state --admin init
state --admin slot-adopt A
state --admin slot-adopt B
state --admin slot-set A status=good "version=$VERSION" primary
state --admin slot-set B status=good "version=$VERSION"
state --admin golden-adopt
state set-primary A
# Bootloader control block at both offsets the vendor U-Boot reads, as boot_message in initramfs/wallview-boot writes it.
{ printf boot-recovery; head -c 51 /dev/zero; printf 'recovery\n'; head -c 1975 /dev/zero; } > "$work/bcb"
for offset in 0 16384; do dd if="$work/bcb" of="$(part misc)" bs=2048 seek=$((offset / 2048)) conv=fsync status=none; done
state status > "$OUT/state.txt"
for line in record=valid primary=A slot_a_status=good slot_b_status=good copy_pending=0 tries=0; do
	grep -qx "$line" "$OUT/state.txt" || fail "state record: no $line in $(tr '\n' ' ' < "$OUT/state.txt")"
done
ok "state record: A good and primary, B good, golden adopted"

save() { dd if="$(part "$1")" of="$OUT/$2" bs=1M count="$3" status=none; }
save cache cache-boot.img 64
save metadata metadata.img 16
save misc misc.img 4
cp "$work/boot.img" "$OUT/boot.img"

echo "== the loader on the result"
INIT=$WALLVIEW/initramfs/init
sed -n '1,/^find_partition() {/{/^[A-Za-z_]*=[^($]*$/p;}' "$INIT" > "$work/functions.sh"
sed -n '/^find_partition() {/,/^}/p; /^wait_partitions() {/,/^}/p' "$INIT" >> "$work/functions.sh"
sed -n '/^TRIES_SECTOR=/,$p' "$INIT" | sed '/^if \[ "\$stage" = loader \]; then$/,$d' > "$work/body.sh"
sed -n '/^if \[ "\$stage" = loader \]; then$/,/^fi$/p' "$INIT" >> "$work/body.sh"
grep -q loader-no-slot-android "$work/body.sh" || fail "the loader block was not found in $INIT"
mkdir "$work/bin"
"$BUSYBOX" --install -s "$work/bin"
cat > "$work/case.sh" <<'CASE'
kexec() {
	if [ "$1" = -e ]; then echo started >> "$EVENTS"; exit 0; fi
	for argument in "$@"; do case $argument in --command-line=*) echo "${argument#--command-line=}" >> "$EVENTS" ;; esac; done
}
reboot() { echo reboot >> "$EVENTS"; exit 0; }
devmem() { echo 0x00000000; }
. "$AB"
. "$WORK/functions.sh"
misc="" primary="" golden=""
wait_partitions
. "$WORK/body.sh"
CASE
start() {
	: > "$work/events"
	unshare -m sh -c 'mount --bind "$1" /proc/cmdline && mount -t tmpfs tmpfs /tmp && shift && exec "$@"' sh "$work/cmdline" \
		env -i PATH="$work/bin" WORK="$work" EVENTS="$work/events" AB="$WALLVIEW/initramfs/ab.sh" "$BUSYBOX" sh "$work/case.sh" > "$work/output" 2>&1 || true
	tr '\n' '|' < "$work/events"
}
expect() {
	local label=$1 want=$2 got
	got=$(start)
	[ "$got" = "$want" ] || fail "$label: got '$got', wanted '$want'; $(tail -c 400 "$work/output")"
	ok "$label"
}
primary="rauc.slot=A $cmdline wallview.slot=primary|started|"
golden="$cmdline wallview.slot=golden|started|"
expect "start 1: slot A" "$primary"
expect "start 2: slot A" "$primary"
expect "start 3 without a healthy boot in between: golden" "$golden"
dd if="$OUT/misc.img" of="$(part misc)" bs=1M conv=fsync status=none
dd if=/dev/zero of="$(part cache)" bs=512 count=1 conv=fsync status=none
expect "boot copy lost: golden on the first start" "$golden"
dd if="$OUT/cache-boot.img" of="$(part cache)" bs=1M conv=fsync status=none

# name, partition start sector, file: what the flashing script writes, with misc last so an unfinished run never autoboots.
{
	for entry in "stback $SLOT_IMAGE" "system $SLOT_IMAGE" "backup $OUT/boot.img" "cache $OUT/cache-boot.img" \
		"metadata $OUT/metadata.img" "recovery $OUT/boot.img" "misc $OUT/misc.img"; do
		read -r name file <<< "$entry"
		read -r start size <<< "$(awk -v name="$name" '$1 == name { print $2, $3 }' <<< "$LAYOUT")"
		[ "$(stat -c %s "$file")" -le $((size * 512)) ] || fail "$file does not fit $name"
		echo "$name $start $size $(basename "$file") $(sha256sum "$file" | cut -d' ' -f1)"
	done
} > "$OUT/plan.txt"
ok "plan written"
cat "$OUT/plan.txt"
