import type {SymbolViewProps} from 'expo-symbols';

/**
 * Returns the symbol of a control that marks something as watched, on each platform: a circle, with
 * a check once it is.
 */
export function watchedSymbol(isWatched: boolean): SymbolViewProps['name'] {
  return isWatched
    ? {ios: 'checkmark.circle', android: 'check_circle'}
    : {ios: 'circle', android: 'radio_button_unchecked'};
}
