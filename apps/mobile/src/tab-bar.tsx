/**
 * The tab bar of signed-in Users, which a screen can hide to cover the whole screen, such as search,
 * and the Screen bar over it.
 */
import {useFocusEffect} from 'expo-router';
import {createContext, use, useCallback} from 'react';

/** The bars that the tabs' layout shows, and what hides them. */
interface TabBar {
  /** Hides the tab bar and the Screen bar, or shows them again */
  setIsHidden: (isHidden: boolean) => void;
  /** Whether each tab docks the Screen bar at its bottom, where the tab bar can't hold it */
  hasDockedScreenBar: boolean;
}

/** The bars, which the tabs' layout provides */
export const TabBarContext = createContext<TabBar>({
  setIsHidden: () => undefined,
  hasDockedScreenBar: false,
});

/** Hides the tab bar, and the Screen bar with it, while the screen that calls it has focus. */
export function useHiddenTabBar() {
  const {setIsHidden} = use(TabBarContext);
  useFocusEffect(
    useCallback(() => {
      setIsHidden(true);
      return () => {
        setIsHidden(false);
      };
    }, [setIsHidden]),
  );
}
