import type {Image} from '@watchclub/api';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
import {View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {SizedImage} from '@/components/contents/sized-image';

/**
 * A Content's poster, `width` points wide, or a placeholder when it has none. Screen readers skip
 * it, as the title is always beside it or on what opens it.
 */
export function Poster({
  image,
  width,
  placeholderSymbol,
}: {
  image: Image | null;
  width: number;
  /** The symbol in the middle of the placeholder, which is blank without one */
  placeholderSymbol?: SymbolViewProps['name'];
}) {
  const subtleForeground = String(useCSSVariable('--color-subtle-foreground'));
  return (
    <View
      className="aspect-2/3 overflow-hidden rounded-lg bg-accent"
      style={{width}}
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
    >
      {image !== null && <SizedImage image={image} style={{flex: 1}} />}
      {image === null && placeholderSymbol !== undefined && (
        <View className="flex-1 items-center justify-center">
          <SymbolView
            name={placeholderSymbol}
            tintColor={subtleForeground}
            size={Math.round(width / 3)}
          />
        </View>
      )}
    </View>
  );
}
