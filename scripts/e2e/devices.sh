#!/usr/bin/env bash
# Creates, shuts down or deletes a worktree's iOS Simulator and Android Emulator, which its end-to-end
# tests run on, both named after it, such as `watchclub-main`, or prepares the one that runs for the
# tests. Skips the platforms whose tools aren't installed: Xcode with an iOS runtime for iOS, and the
# Android SDK, in ANDROID_HOME, with a system image for Android.
# Usage: devices.sh create|shutdown|delete <name>
#        devices.sh prepare <name> <.app or .apk>
set -euo pipefail

action=${1:-}
name=${2:-}
build=${3:-}
if [[ ! $action =~ ^(create|shutdown|delete|prepare)$ || -z $name ||
  ($action == prepare && -z $build) ]]; then
  echo "Usage: $0 create|shutdown|delete <name>, or $0 prepare <name> <.app or .apk>" >&2
  exit 1
fi

# avdmanager and the emulator look for Emulators in different folders when XDG_CONFIG_HOME is set
export ANDROID_AVD_HOME=${ANDROID_AVD_HOME:-$HOME/.android/avd}
android_sdk=${ANDROID_HOME:-$HOME/Library/Android/sdk}
avdmanager=$android_sdk/cmdline-tools/latest/bin/avdmanager
adb=$android_sdk/platform-tools/adb

has_ios() {
  xcrun simctl help >/dev/null 2>&1
}

has_android() {
  [[ -x $avdmanager && -x $adb && -n ${JAVA_HOME:-} ]]
}

# Prints the UDID of the Simulator, or nothing when there's none
simulator_udid() {
  xcrun simctl list devices --json | node --input-type=module -e "
    import {text} from 'node:stream/consumers';
    const {devices} = JSON.parse(await text(process.stdin));
    const simulator = Object.values(devices).flat().find(device => device.name === process.argv[1]);
    console.log(simulator?.udid ?? '');
  " "$name"
}

create_simulator() {
  if [[ -n $(simulator_udid) ]]; then
    return
  fi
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
    echo "No iOS Simulator for the end-to-end tests: Xcode has no iOS runtime, which its settings" \
      "install under Components" >&2
    return
  fi
  xcrun simctl create "$name" "$device_type" "$runtime" >/dev/null
}

create_emulator() {
  if [[ -e $ANDROID_AVD_HOME/$name.ini ]]; then
    return
  fi
  # The newest system image, of the Mac's architecture
  local image
  image=$(find "$android_sdk/system-images" -mindepth 3 -maxdepth 3 -type d -name "$(android_abi)" |
    sort -V | tail -1)
  if [[ -z $image ]]; then
    echo "No Android Emulator for the end-to-end tests: the Android SDK has no system image, which" \
      "Android Studio's SDK Manager installs" >&2
    return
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
  echo "target=$api" >>"$ANDROID_AVD_HOME/$name.avd/config.ini"
}

# Installs the build on the Simulator, which runs, and turns off the offer to save the password after
# signing in, which covers the app
prepare_simulator() {
  local udid
  udid=$(simulator_udid)
  xcrun simctl install "$udid" "$build"
  xcrun simctl spawn "$udid" defaults write com.apple.WebUI SavePasswords -bool false
  xcrun simctl spawn "$udid" defaults write com.apple.WebUI AutoFillPasswords -bool false
  xcrun simctl spawn "$udid" defaults write com.apple.Passwords AutoFillPromptDisabled -bool true
  # Settings apply once the process that caches them starts again
  xcrun simctl spawn "$udid" killall cfprefsd 2>/dev/null || true
}

android_abi() {
  if [[ $(uname -m) == arm64 ]]; then echo arm64-v8a; else echo x86_64; fi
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

shutdown_devices() {
  if has_ios; then
    local udid
    udid=$(simulator_udid)
    if [[ -n $udid ]]; then
      xcrun simctl shutdown "$udid" 2>/dev/null || true
    fi
  fi
  if has_android; then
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
  fi
}

case $action in
  create)
    if has_ios; then create_simulator; fi
    if has_android; then create_emulator; fi
    ;;
  shutdown)
    shutdown_devices
    ;;
  # Installs the build without the time limit of e2e's own install, which an Emulator that just
  # booted can exceed
  prepare)
    case $build in
      *.app) prepare_simulator ;;
      *.apk) "$adb" -s "$(emulator_serial)" install -r "$build" >/dev/null ;;
    esac
    ;;
  delete)
    shutdown_devices
    if has_ios; then
      udid=$(simulator_udid)
      if [[ -n $udid ]]; then
        xcrun simctl delete "$udid"
      fi
    fi
    if has_android && [[ -e $ANDROID_AVD_HOME/$name.ini ]]; then
      "$avdmanager" delete avd --name "$name" >/dev/null 2>&1
    fi
    ;;
esac
