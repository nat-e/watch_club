#!/usr/bin/env bash
# Starts and deletes the iOS Simulator and Android Emulator that a worktree's end-to-end tests run on,
# named after it, such as `watchclub-main`. `start` creates a new device, boots it without a window and
# installs the development build of the native code. `delete` also takes a device that a killed run
# left, and deletes both without a platform. The tests start and delete them, see e2e/devices.ts.
# Run it from the worktree: its teardown runs the primary worktree's copy of this script.
# Usage: devices.sh start <name> ios|android
#        devices.sh delete <name> [ios|android]
set -euo pipefail

action=${1:-}
name=${2:-}
platform=${3:-}

usage() {
  echo "Usage: $0 start <name> ios|android, or $0 delete <name> [ios|android]" >&2
  exit 1
}

if [[ -z $action || -z $name ]]; then
  usage
fi
# The name goes into file paths and patterns, and must never be a personal device's
if [[ ! $name =~ ^watchclub-[A-Za-z0-9_-]+$ ]]; then
  echo "The device's name must start with watchclub-, followed by letters, digits, _ or -" >&2
  exit 1
fi

# avdmanager and the emulator look for Emulators in different folders when XDG_CONFIG_HOME is set
export ANDROID_AVD_HOME=${ANDROID_AVD_HOME:-$HOME/.android/avd}
android_sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk}
avdmanager=$android_sdk/cmdline-tools/latest/bin/avdmanager
adb=$android_sdk/platform-tools/adb

# The worktree it runs from, rather than the script's own
worktree=$(git rev-parse --show-toplevel)
# The script's own repository, whose tools are installed even when the worktree's aren't
script_repository=$(cd "$(dirname "$0")/../.." && pwd)

# Prints the path of the platform's development build, or fails with the command that makes it
find_build() {
  node "$worktree/apps/mobile/scripts/development-build.mjs" path "$1"
}

# Prints the serial of the running Emulator, such as `emulator-5554`, or nothing when it doesn't run
emulator_serial() {
  local serial
  for serial in $("$adb" devices | sed -nE 's/^(emulator-[0-9]+)[[:space:]]+device$/\1/p'); do
    if [[ $("$adb" -s "$serial" emu avd name 2>/dev/null | head -1 | tr -d '\r') == "$name" ]]; then
      echo "$serial"
      return
    fi
  done
}

# Creates the Simulator, and prints its UDID
create_simulator() {
  # The newest iOS runtime, and the newest iPhone it runs, which it lists first
  local runtime device_type
  read -r runtime device_type < <(xcrun simctl list runtimes --json | node --input-type=module -e "
    import {text} from 'node:stream/consumers';
    const {runtimes} = JSON.parse(await text(process.stdin));
    const runtime = runtimes.filter(runtime => runtime.platform === 'iOS' && runtime.isAvailable).at(-1);
    const iphone = runtime?.supportedDeviceTypes.find(type => type.productFamily === 'iPhone');
    console.log(runtime?.identifier ?? '', iphone?.identifier ?? '');
  ")
  if [[ -z $device_type ]]; then
    echo "Xcode has no iOS Simulator runtime: install one in its settings, under Components" >&2
    exit 1
  fi
  xcrun simctl create "$name" "$device_type" "$runtime"
}

create_emulator() {
  if [[ ! -x $avdmanager || -z ${JAVA_HOME:-} ]]; then
    echo "Creating an Android Emulator needs the Android SDK's command-line tools, and JAVA_HOME" >&2
    exit 1
  fi
  # The newest system image, of the Mac's architecture
  local abi image
  if [[ $(uname -m) == arm64 ]]; then abi=arm64-v8a; else abi=x86_64; fi
  image=$(find "$android_sdk/system-images" -mindepth 3 -maxdepth 3 -type d -name "$abi" |
    sort -V | tail -1)
  if [[ -z $image ]]; then
    echo "The Android SDK has no system image: install one in Android Studio's SDK Manager" >&2
    exit 1
  fi
  image=${image#"$android_sdk/"}
  local output
  if ! output=$(echo no | "$avdmanager" create avd --name "$name" --package "${image//\//;}" \
    --device pixel_9 2>&1); then
    echo "$output" >&2
    exit 1
  fi

  # avdmanager can't read a minor API level, such as android-37.2, and writes android-0, with which
  # the emulator doesn't use the Mac's hypervisor and never starts Android
  local api
  api=$(echo "$image" | cut -d/ -f2)
  local ini=$ANDROID_AVD_HOME/$name.ini
  sed "s/^target=.*/target=$api/" "$ini" >"$ini.new"
  mv "$ini.new" "$ini"
  # It also turns the graphics chip off, and the emulator then draws with the CPU, on several cores
  local config=$ANDROID_AVD_HOME/$name.avd/config.ini
  grep -v -E '^(target|hw\.gpu\.enabled|hw\.gpu\.mode) *=' "$config" >"$config.new"
  printf 'target=%s\nhw.gpu.enabled=yes\nhw.gpu.mode=host\n' "$api" >>"$config.new"
  mv "$config.new" "$config"
}

start_simulator() {
  local build bundle_id udid
  build=$(find_build ios)
  bundle_id=$(plutil -extract CFBundleIdentifier raw "$build/Info.plist")
  delete_simulator
  udid=$(create_simulator)
  # Boots it without opening the Simulator app
  xcrun simctl bootstatus "$udid" -b >/dev/null
  xcrun simctl install "$udid" "$build"

  # Turns off the offer to save the password after signing in, which covers the app. The settings
  # apply once the process that caches them starts again
  xcrun simctl spawn "$udid" defaults write com.apple.WebUI SavePasswords -bool false
  xcrun simctl spawn "$udid" defaults write com.apple.WebUI AutoFillPasswords -bool false
  xcrun simctl spawn "$udid" defaults write com.apple.Passwords AutoFillPromptDisabled -bool true
  # Lets a test open the app's links without iOS asking first
  xcrun simctl spawn "$udid" defaults write com.apple.launchservices.schemeapproval \
    'com.apple.CoreSimulator.CoreSimulatorBridge-->watchclub' -string "$bundle_id"
  xcrun simctl spawn "$udid" killall cfprefsd 2>/dev/null || true
}

start_emulator() {
  local build serial
  build=$(find_build android)
  delete_emulator
  create_emulator

  # Detached from this script, which ends once Android has booted. Without a snapshot, it doesn't save
  # its memory on the disk
  nohup "$android_sdk/emulator/emulator" -avd "$name" -no-window -no-audio -no-boot-anim -no-snapshot \
    </dev/null >"${TMPDIR:-/tmp}/$name-emulator.log" 2>&1 &
  for _ in {1..120}; do
    serial=$(emulator_serial)
    [[ -n $serial ]] && break
    sleep 1
  done
  if [[ -z $serial ]]; then
    echo "The Android Emulator $name didn't start: see ${TMPDIR:-/tmp}/$name-emulator.log" >&2
    exit 1
  fi
  for _ in {1..180}; do
    [[ $("$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r') == 1 ]] && break
    sleep 1
  done
  # Without the time limit of e2e's own install, which an Emulator that just booted can exceed
  "$adb" -s "$serial" install "$build" >/dev/null
  # Turns off the hint that Android shows once over the first app to fill the screen, such as the
  # Player, whose controls it covers
  "$adb" -s "$serial" shell settings put secure immersive_mode_confirmations confirmed
}

# Stops the agent-device process that drives the platform's device, if a run started one, with all that
# it runs, and deletes its state. e2e/devices.ts gives the same folder to the tests
stop_agent_device() {
  local state=$worktree/tmp/agent-device/$1
  if [[ -d $state ]]; then
    pnpm --silent --dir "$script_repository/e2e" exec \
      agent-device daemon stop --clean --state-dir "$state" >/dev/null
    rm -rf "$state"
  fi
}

# Deletes every Simulator with the name, as a killed run can leave one beside the next run's
delete_simulator() {
  local udid
  stop_agent_device ios
  for udid in $(xcrun simctl list devices | sed -nE "s/^ *$name \(([0-9A-F-]{36})\).*/\1/p"); do
    xcrun simctl delete "$udid"
  done
}

delete_emulator() {
  stop_agent_device android
  # Found by its process, as adb doesn't know an Emulator that's still booting
  local process="$android_sdk/emulator/.* -avd $name( |$)"
  # Killed at once: its files are deleted next, so it has nothing to save, and it may hang
  pkill -9 -f "$process" || true
  # Its files can only go once it has ended
  while pgrep -f "$process" >/dev/null; do
    sleep 0.2
  done
  rm -rf "$ANDROID_AVD_HOME/$name.avd" "$ANDROID_AVD_HOME/$name.ini"
}

case $action/$platform in
  start/ios) start_simulator ;;
  start/android) start_emulator ;;
  delete/ios) delete_simulator ;;
  delete/android) delete_emulator ;;
  delete/)
    delete_emulator
    # Only on a Mac with Xcode
    if xcrun simctl help >/dev/null 2>&1; then
      delete_simulator
    fi
    ;;
  *) usage ;;
esac
