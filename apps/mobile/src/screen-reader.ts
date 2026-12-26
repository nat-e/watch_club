import {useEffect, useState} from 'react';
import {AccessibilityInfo} from 'react-native';

/** Returns whether VoiceOver or TalkBack is on. */
export function useIsScreenReaderOn(): boolean {
  const [isOn, setIsOn] = useState(false);

  useEffect(() => {
    void AccessibilityInfo.isScreenReaderEnabled().then(setIsOn);
    const subscription = AccessibilityInfo.addEventListener('screenReaderChanged', setIsOn);
    return () => {
      subscription.remove();
    };
  }, []);

  return isOn;
}
