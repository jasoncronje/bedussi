#!/usr/bin/env bash
# Stage 1: inventory. Runs from the Mac, connects to the hub over SSH, and
# collects a read-only picture of what runs on the hub into
#   captures/<date>/inventory/
#
# READ-ONLY. It changes NOTHING on the hub: no files written there, no services
# touched. Every command is a read or a listing. Missing tools are recorded as
# absent, not installed.
#
# Usage: tools/capture/inventory.sh <hub-address>
#        BEDUSSI_HUB=10.0.0.5 tools/capture/inventory.sh

LIB="$(dirname "$0")/_lib.sh"
# shellcheck source=_lib.sh
. "$LIB"

hub_resolve "${1:-}"

banner "Stage 1: INVENTORY (read-only)
Hub:      ${SSH_USER}@${HUB}:${PORT}
Collects: hardware, OS, processes, services, sockets, radios, Eight Sleep files,
          and which capture tools are present.
Changes on the hub: NONE (reads and listings only).
Saves to: ${CAPTURE_DIR}/inventory/"

hub_check

OUT="$(capture_dir inventory)"
note "writing to $OUT"

# One remote POSIX sh script. It must work on BusyBox: no bashisms, test every
# tool with command -v, fall back where common commands are missing.
hub_sh > "${OUT}/inventory.txt" <<'REMOTE'
set -u
LC_ALL=C; export LC_ALL

sec() { printf '\n\n########## %s ##########\n' "$1"; }

# have TOOL: run the rest if present, else record absent.
have() {
  t="$1"; shift
  if command -v "$t" >/dev/null 2>&1; then
    "$@"
  else
    printf '[absent] %s not installed\n' "$t"
  fi
}

# cat a file if it exists, else say so.
show() {
  if [ -r "$1" ]; then cat "$1"; else printf '[missing] %s\n' "$1"; fi
}

sec "META"
printf 'collected_at_utc=%s\n' "$(date -u '+%Y-%m-%dT%H:%M:%SZ' 2>/dev/null || date)"
printf 'uname=%s\n' "$(uname -a)"
printf 'id=%s\n' "$(id)"

sec "OS / VERSION"
show /etc/rat_version
show /etc/os-release
printf 'device-label: '; show /persistent/deviceinfo/device-label 2>/dev/null || true
show /deviceinfo/device-label

sec "KERNEL CMDLINE / BOOT SLOT"
show /proc/cmdline
# A/B slot hints, if the bootloader exposes them in userspace:
have fw_printenv fw_printenv current_slot 2>/dev/null || printf '[absent] fw_printenv\n'

sec "CPU"
show /proc/cpuinfo

sec "MEMORY"
show /proc/meminfo

sec "DISK / FREE SPACE"
df -h 2>/dev/null || df
printf '\n-- block devices --\n'
have lsblk lsblk
printf '\n-- mounts --\n'
show /proc/mounts

sec "FLASH (eMMC / SD): SIZE, MAKER, WEAR"
# Settles the flash size (8 vs 32 GB) and how worn it is. All reads from
# /sys and /proc; the optional `mmc extcsd read` only reads a register.
show /proc/partitions
printf '\n-- uptime (context for the write counters below) --\n'
show /proc/uptime
for d in /sys/block/mmcblk[0-9] /sys/block/mmcblk[0-9][0-9]; do
  [ -d "$d" ] || continue
  n="${d##*/}"
  printf '\n-- %s --\n' "$n"
  if [ -r "$d/size" ]; then
    s=$(cat "$d/size")
    printf 'size_sectors=%s size_bytes=%s\n' "$s" "$((s * 512))"
  fi
  for f in type name manfid oemid date rev serial life_time pre_eol_info fwrev; do
    [ -r "$d/device/$f" ] && printf '%s=%s\n' "$f" "$(cat "$d/device/$f")"
  done
  # Field 7 is sectors written since boot: divide by uptime for a write rate.
  [ -r "$d/stat" ] && printf 'stat=%s\n' "$(cat "$d/stat")"
  if command -v mmc >/dev/null 2>&1; then
    mmc extcsd read "/dev/$n" 2>&1 | grep -iE 'life|eol|EXT_CSD_REV|SEC_COUNT' || true
  else
    printf '[absent] mmc (mmc-utils) not installed\n'
  fi
done

sec "PROCESS TREE (with command lines)"
if ps axjf >/dev/null 2>&1; then
  ps axjf
elif ps -ef >/dev/null 2>&1; then
  ps -ef
else
  ps w   # busybox
fi

sec "FULL CMDLINES FROM /proc (busybox-safe)"
for p in /proc/[0-9]*; do
  pid=${p#/proc/}
  if [ -r "$p/cmdline" ]; then
    cl=$(tr '\0' ' ' < "$p/cmdline")
    [ -n "$cl" ] && printf '%6s  %s\n' "$pid" "$cl"
  fi
done 2>/dev/null

sec "SYSTEMD UNITS"
have systemctl systemctl list-units --no-pager --all
printf '\n-- unit files --\n'
have systemctl systemctl list-unit-files --no-pager

sec "UNIT FILES FOR EIGHT SLEEP SERVICES (contents)"
for u in dac frankenfirmware swupdate swupdate.socket telegraf vector capybara; do
  printf '\n--- %s ---\n' "$u"
  if command -v systemctl >/dev/null 2>&1; then
    systemctl cat "$u" 2>/dev/null || printf '[no unit %s]\n' "$u"
  else
    printf '[systemctl absent]\n'
  fi
done

sec "LISTENING SOCKETS (TCP/UDP)"
if command -v ss >/dev/null 2>&1; then
  ss -tulpn
elif command -v netstat >/dev/null 2>&1; then
  netstat -tulpn 2>/dev/null || netstat -tuln
else
  printf '[absent] ss and netstat\n'
fi

sec "UNIX SOCKETS"
if command -v ss >/dev/null 2>&1; then
  ss -xlp
elif command -v netstat >/dev/null 2>&1; then
  netstat -xl 2>/dev/null
else
  printf '[absent] ss and netstat\n'
fi
printf '\n-- dac.sock path from frank.sh --\n'
if [ -r /opt/eight/bin/frank.sh ]; then
  grep -i 'DAC_SOCKET' /opt/eight/bin/frank.sh 2>/dev/null || printf '[no DAC_SOCKET line]\n'
else
  printf '[missing] /opt/eight/bin/frank.sh\n'
fi
printf '\n-- candidate dac.sock files --\n'
ls -l /persistent/deviceinfo/dac.sock /deviceinfo/dac.sock 2>/dev/null || printf '[none at known paths]\n'

sec "OPEN FILES / FDS of frank, dac, capybara"
for name in frank dac Eight.Capybara capybara; do
  printf '\n--- %s ---\n' "$name"
  # resolve pids without pgrep if needed
  pids=""
  if command -v pgrep >/dev/null 2>&1; then
    pids=$(pgrep -f "$name" 2>/dev/null)
  else
    for p in /proc/[0-9]*; do
      if [ -r "$p/cmdline" ] && tr '\0' ' ' < "$p/cmdline" | grep -q "$name"; then
        pids="$pids ${p#/proc/}"
      fi
    done
  fi
  if [ -z "$pids" ]; then printf '[not running]\n'; continue; fi
  for pid in $pids; do
    printf '-- pid %s fds --\n' "$pid"
    if command -v lsof >/dev/null 2>&1; then
      lsof -p "$pid" 2>/dev/null
    else
      ls -l "/proc/$pid/fd" 2>/dev/null || printf '[no /proc/%s/fd]\n' "$pid"
    fi
  done
done

sec "BLUETOOTH ADAPTERS"
have hciconfig hciconfig -a
printf '\n-- bluetoothctl show --\n'
have bluetoothctl sh -c 'bluetoothctl show 2>/dev/null; bluetoothctl devices 2>/dev/null; bluetoothctl paired-devices 2>/dev/null'
printf '\n-- rfkill --\n'
have rfkill rfkill list

sec "WIFI STATE"
have nmcli nmcli -t device status
printf '\n'
have nmcli nmcli -t connection show
printf '\n-- iw dev --\n'
have iw iw dev

sec "USB DEVICES"
have lsusb lsusb
printf '\n-- /sys/bus/usb devices --\n'
ls -l /sys/bus/usb/devices 2>/dev/null || printf '[none]\n'

sec "SERIAL PORTS"
ls -l /dev/ttymxc* /dev/ttyUSB* /dev/ttyACM* 2>/dev/null || printf '[no serial devices listed]\n'
printf '\n-- processes holding serial ports --\n'
if command -v fuser >/dev/null 2>&1; then
  fuser -v /dev/ttymxc0 /dev/ttymxc2 2>&1 || true
else
  printf '[absent] fuser\n'
fi

sec "EIGHT SLEEP FILES (listings + sizes + hashes, NOT contents)"
# Hash tool: prefer sha256sum, fall back to md5sum, else just list.
hashcmd=""
if command -v sha256sum >/dev/null 2>&1; then hashcmd=sha256sum
elif command -v md5sum   >/dev/null 2>&1; then hashcmd=md5sum
fi
for d in /opt/eight /home/dac/app /persistent /deviceinfo /persistent/deviceinfo; do
  printf '\n--- %s (tree) ---\n' "$d"
  if [ -d "$d" ]; then
    ls -laR "$d" 2>/dev/null | head -n 2000
  else
    printf '[missing] %s\n' "$d"
  fi
done
if [ -n "$hashcmd" ]; then
  printf '\n--- hashes of files under /opt/eight and /home/dac/app (first 500) ---\n'
  find /opt/eight /home/dac/app -type f 2>/dev/null | head -n 500 | while read -r f; do
    $hashcmd "$f" 2>/dev/null
  done
else
  printf '\n[no sha256sum/md5sum: skipping hashes]\n'
fi

sec "RAW SENSOR DATA PRESENCE"
printf '-- *.RAW under /persistent --\n'
ls -l /persistent/*.RAW 2>/dev/null | head -n 50 || printf '[no .RAW files]\n'
printf '\n-- jetstream dir --\n'
ls -ld /persistent/jetstream 2>/dev/null || printf '[no /persistent/jetstream]\n'
printf '\n-- NATS listening on 4222? --\n'
if command -v ss >/dev/null 2>&1; then ss -tlnp 2>/dev/null | grep 4222 || printf '[4222 not listening]\n'
else netstat -tln 2>/dev/null | grep 4222 || printf '[4222 not listening / no netstat]\n'; fi

sec "CAPTURE TOOLS PRESENT?"
for t in btmon hcidump hcitool strace tcpdump nats nats-sub python3 dbus-monitor \
         socat ltrace gdb tshark; do
  if command -v "$t" >/dev/null 2>&1; then
    printf '[present] %-12s %s\n' "$t" "$(command -v "$t")"
  else
    printf '[absent]  %s\n' "$t"
  fi
done

sec "DONE"
REMOTE

note "inventory saved."
echo
echo "Read it:   less \"${OUT}/inventory.txt\""
echo "Key things to check next (they decide Stage 2 method):"
echo "  * 'CAPTURE TOOLS PRESENT?' — is strace / btmon / tcpdump there?"
echo "  * 'OPEN FILES ... frank' — which socket/transport frank holds."
echo "  * 'BLUETOOTH ADAPTERS' and 'WIFI STATE' — Base/speaker transport."
echo "  * 'RAW SENSOR DATA PRESENCE' — .RAW files vs NATS."
