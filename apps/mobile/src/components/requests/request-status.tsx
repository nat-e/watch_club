import type {ContentRequestStatus} from '@watchclub/api';
import {downloadedPercent, useRequestStatusWords} from '@watchclub/core/requests/requests';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
import {Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';

/** The symbol of each Content Request Status: SF Symbols on iOS, Material Symbols on Android */
const STATUS_SYMBOLS: Record<ContentRequestStatus['kind'], SymbolViewProps['name']> = {
  searching: {ios: 'magnifyingglass', android: 'search'},
  // biome-ignore lint/style/useNamingConvention: the API's statuses are snake_case
  not_found: {ios: 'questionmark.circle', android: 'search_off'},
  // biome-ignore lint/style/useNamingConvention: the API's statuses are snake_case
  not_released: {ios: 'calendar', android: 'calendar_month'},
  downloading: {ios: 'arrow.down.circle', android: 'download'},
  importing: {ios: 'arrow.down.circle', android: 'download'},
  failed: {ios: 'exclamationmark.circle', android: 'error'},
  completed: {ios: 'checkmark.circle', android: 'check_circle'},
};

/**
 * A Content Request Status: its symbol and words, such as "52% downloaded", with a bar of how much
 * is done while a Source downloads it. The symbol stands out while the download moves, and warns
 * when it's stuck.
 */
export function RequestStatus({status}: {status: ContentRequestStatus}) {
  const statusWords = useRequestStatusWords();
  const [primary, destructive, mutedForeground] = useCSSVariable([
    '--color-primary',
    '--color-destructive',
    '--color-muted-foreground',
  ]).map(value => String(value));
  const words = statusWords(status);
  const percent = downloadedPercent(status);
  let symbolColor = mutedForeground;
  if (status.kind === 'downloading' || status.kind === 'importing') {
    symbolColor = primary;
  } else if (status.kind === 'failed') {
    symbolColor = destructive;
  }

  return (
    <View className="gap-1.5">
      <View className="flex-row items-center gap-2">
        <SymbolView name={STATUS_SYMBOLS[status.kind]} tintColor={symbolColor} size={16} />
        <Text className="flex-1 text-sm text-foreground" numberOfLines={1}>
          {words}
        </Text>
      </View>
      {percent !== null && (
        <View
          accessibilityRole="progressbar"
          accessibilityLabel={words}
          accessibilityValue={{min: 0, max: 100, now: percent}}
          className="h-1.5 overflow-hidden rounded-full bg-muted"
        >
          <View className="h-full rounded-full bg-primary" style={{width: `${percent}%`}} />
        </View>
      )}
    </View>
  );
}
