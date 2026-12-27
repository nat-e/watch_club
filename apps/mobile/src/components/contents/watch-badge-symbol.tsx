import {SymbolView} from 'expo-symbols';
import {useCSSVariable} from 'uniwind';

/**
 * The symbol of a watch badge: a check once the User finished the Content, or a half circle until
 * then.
 */
export function WatchBadgeSymbol({isWatched, size}: {isWatched: boolean; size: number}) {
  const [success, primary] = useCSSVariable(['--color-success', '--color-primary']);
  return (
    <SymbolView
      name={
        isWatched
          ? {ios: 'checkmark', android: 'check'}
          : {ios: 'circle.lefthalf.filled', android: 'contrast'}
      }
      tintColor={String(isWatched ? success : primary)}
      size={size}
    />
  );
}
