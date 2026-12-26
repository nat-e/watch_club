/**
 * Whether a screen reader is on, for the whole app: a component that mounts while the User scrolls
 * knows it at once.
 */
import {useSyncExternalStore} from 'react';
import {AccessibilityInfo} from 'react-native';

let isScreenReaderOn = false;
const listeners = new Set<() => void>();

void AccessibilityInfo.isScreenReaderEnabled().then(setIsScreenReaderOn);
AccessibilityInfo.addEventListener('screenReaderChanged', setIsScreenReaderOn);

/** Returns whether VoiceOver or TalkBack is on. */
export function useIsScreenReaderOn(): boolean {
  return useSyncExternalStore(subscribe, () => isScreenReaderOn);
}

/** Keeps whether it's on, and tells the components that read it. */
function setIsScreenReaderOn(isOn: boolean): void {
  isScreenReaderOn = isOn;
  for (const listener of listeners) {
    listener();
  }
}

/** Calls the listener when the screen reader turns on or off, until the function it returns. */
function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
