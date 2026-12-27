import {SymbolView} from 'expo-symbols';
import {useCSSVariable} from 'uniwind';

/**
 * The circle of a control that marks something as watched, with a green check once it is. Until
 * then, it has the `color` of the control around it.
 */
export function WatchedSymbol({isWatched, color}: {isWatched: boolean; color: string}) {
  const success = String(useCSSVariable('--color-success'));
  return (
    <SymbolView
      name={
        isWatched
          ? {ios: 'checkmark.circle', android: 'check_circle'}
          : {ios: 'circle', android: 'radio_button_unchecked'}
      }
      tintColor={isWatched ? success : color}
      size={22}
    />
  );
}
