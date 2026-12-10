import type {ContentRequestStatus, RequestOnTheWay} from '@watchclub/api';
import {downloadedPercent, useRequestOnTheWayWords} from '@watchclub/core/requests/requests';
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
 * Returns the color of a Content Request Status's symbol, as in the Phoenix app: purple while a
 * Source downloads it, red when it's stuck, and quiet otherwise.
 */
export function useRequestStatusColor(status: ContentRequestStatus): string {
  const [highlight, destructive, subtleForeground] = useCSSVariable([
    '--color-highlight',
    '--color-destructive',
    '--color-subtle-foreground',
  ]);
  if (status.kind === 'downloading' || status.kind === 'importing') {
    return String(highlight);
  }
  return String(status.kind === 'failed' ? destructive : subtleForeground);
}

/** The symbol of a Content Request Status, `color` or else in its own color. */
export function RequestStatusSymbol({
  status,
  size,
  color,
}: {
  status: ContentRequestStatus;
  size: number;
  color?: string;
}) {
  const ownColor = useRequestStatusColor(status);
  return (
    <SymbolView name={STATUS_SYMBOLS[status.kind]} tintColor={color ?? ownColor} size={size} />
  );
}

/**
 * The status of a Content Request on the way, as My Requests shows it: its symbol and words, such
 * as "52% downloaded" or "3 of 10 episodes ready", with a bar under them while a Source downloads
 * it.
 */
export function RequestStatus({
  request,
  instanceAdministrator,
}: {
  request: RequestOnTheWay;
  /** The Instance Administrator's Username, whom the words name when the download is stuck */
  instanceAdministrator: string;
}) {
  const onTheWayWords = useRequestOnTheWayWords();
  const words = onTheWayWords(request, instanceAdministrator);
  const {status} = request;
  const percent = downloadedPercent(status);

  return (
    <View className="gap-related">
      <View className="flex-row items-center gap-tight">
        <RequestStatusSymbol status={status} size={16} />
        <Text className="flex-1 text-sm text-muted-foreground" numberOfLines={2}>
          {words}
        </Text>
      </View>
      {percent !== null && (
        <View
          accessibilityRole="progressbar"
          accessibilityLabel={words}
          accessibilityValue={{min: 0, max: 100, now: percent}}
          className="h-1 max-w-48 overflow-hidden rounded-full bg-border"
        >
          <View className="h-full rounded-full bg-primary" style={{width: `${percent}%`}} />
        </View>
      )}
    </View>
  );
}
