import type {Image} from '@watchclub/api';
import {SymbolView, type SymbolViewProps} from 'expo-symbols';
import type {ReactNode} from 'react';
import {View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {SizedImage} from '@/components/contents/sized-image';

/**
 * A Content's poster, `width` points wide, or a placeholder when it has none. Screen readers skip
 * it, as the Content's title is always beside it.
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

/**
 * The middle of the poster at the top of its parent, where its button shows. It sits beside the
 * pressable that holds the poster, so that screen readers reach both, and taps beside the button go
 * through to the poster.
 */
export function PosterOverlay({children}: {children: ReactNode}) {
  return (
    <View
      pointerEvents="box-none"
      className="absolute inset-x-0 top-0 aspect-2/3 items-center justify-center"
    >
      {children}
    </View>
  );
}
