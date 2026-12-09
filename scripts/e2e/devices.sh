#!/usr/bin/env bash
# Starts, stops or deletes a worktree's iOS Simulator or Android Emulator, which its end-to-end tests
# run on, named after it, such as `watchclub-main`. They run without a window. `start` creates the
# device unless it exists, boots it unless it runs, and installs the build. The tests start and stop
# them, see e2e/devices.ts.
# Usage: devices.sh start <name> ios|android <.app or .apk>
#        devices.sh stop <name> ios|android
#        devices.sh delete <name>
set -euo pipefail

action=${1:-}
name=${2:-}
platform=${3:-}
build=${4:-}

usage() {
  echo "Usage: $0 start <name> ios|android <build>, $0 stop <name> ios|android, or $0 delete <name>" >&2
  exit 1
}

# avdmanager and the emulator look for Emulators in different folders when XDG_CONFIG_HOME is set
export ANDROID_AVD_HOME=${ANDROID_AVD_HOME:-$HOME/.android/avd}
android_sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk}
avdmanager=$android_sdk/cmdline-tools/latest/bin/avdmanager
adb=$android_sdk/platform-tools/adb

# Prints the UDID of the Simulator, or nothing when there's none. With `available`, only prints it
# when its iOS runtime is still installed
simulator_udid() {
  xcrun simctl list devices --json | node --input-type=module -e "
    import {text} from 'node:stream/consumers';
    const {devices} = JSON.parse(await text(process.stdin));
    const simulator = Object.values(devices)
      .flat()
      .find(device => device.name === process.argv[1] && (process.argv[2] !== 'available' || device.isAvailable));
    console.log(simulator?.udid ?? '');
  " "$name" "${1:-}"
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
  xcrun simctl create "$name" "$device_type" "$runtime" >/dev/null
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
  local udid
  udid=$(simulator_udid available)
  if [[ -z $udid ]]; then
    # A Simulator whose iOS runtime was removed can't boot: it's created again on the newest one
    local stale
    stale=$(simulator_udid)
    if [[ -n $stale ]]; then
      xcrun simctl delete "$stale"
    fi
    create_simulator
    udid=$(simulator_udid)
  fi
  # Boots it unless it runs, without opening the Simulator app
  xcrun simctl bootstatus "$udid" -b >/dev/null
  xcrun simctl install "$udid" "$build"

  # Turns off the offer to save the password after signing in, which covers the app. The settings
  # apply once the process that caches them starts again
  xcrun simctl spawn "$udid" defaults write com.apple.WebUI SavePasswords -bool false
  xcrun simctl spawn "$udid" defaults write com.apple.WebUI AutoFillPasswords -bool false
  xcrun simctl spawn "$udid" defaults write com.apple.Passwords AutoFillPromptDisabled -bool true
  xcrun simctl spawn "$udid" killall cfprefsd 2>/dev/null || true
}

start_emulator() {
  if [[ ! -e $ANDROID_AVD_HOME/$name.ini ]]; then
    create_emulator
  fi
  local serial
  serial=$(emulator_serial)
  if [[ -z $serial ]]; then
    # Detached from this script, which ends once Android has booted
    nohup "$android_sdk/emulator/emulator" -avd "$name" -no-window -no-audio -no-boot-anim \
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
  fi
  for _ in {1..180}; do
    [[ $("$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r') == 1 ]] && break
    sleep 1
  done
  # Without the time limit of e2e's own install, which an Emulator that just booted can exceed
  "$adb" -s "$serial" install -r "$build" >/dev/null
}

stop_simulator() {
  local udid
  udid=$(simulator_udid)
  if [[ -n $udid ]]; then
    xcrun simctl shutdown "$udid" 2>/dev/null || true
  fi
}

stop_emulator() {
  local serial
  serial=$(emulator_serial)
  if [[ -n $serial ]]; then
    "$adb" -s "$serial" emu kill >/dev/null
    # The emulator takes a few seconds to stop
    for _ in {1..30}; do
      "$adb" devices | grep -q "^$serial[[:space:]]" || break
      sleep 1
    done
  fi
}

# Deletes both devices, skipping the platforms whose tools aren't installed
delete_devices() {
  if xcrun simctl help >/dev/null 2>&1; then
    stop_simulator
    local udid
    udid=$(simulator_udid)
    if [[ -n $udid ]]; then
      xcrun simctl delete "$udid"
    fi
  fi
  if [[ -x $adb ]]; then
    stop_emulator
  fi
  rm -rf "$ANDROID_AVD_HOME/$name.avd" "$ANDROID_AVD_HOME/$name.ini"
}

if [[ -z $name ]]; then
  usage
fi
case $action/$platform in
  start/ios)
    [[ -n $build ]] || usage
    start_simulator
    ;;
  start/android)
    [[ -n $build ]] || usage
    start_emulator
    ;;
  stop/ios) stop_simulator ;;
  stop/android) stop_emulator ;;
  delete/) delete_devices ;;
  *) usage ;;
esac
