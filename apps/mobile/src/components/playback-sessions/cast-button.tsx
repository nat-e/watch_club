import {useTranslation} from 'react-i18next';
import {Pressable, View} from 'react-native';
import {Path, Svg} from 'react-native-svg';

/**
 * The button that casts to a TV, with Google Cast's symbol, which iOS doesn't have. Screen readers
 * still reach it while it doesn't show.
 */
export function CastButton({
  isShown,
  onPress,
  className,
}: {
  isShown: boolean;
  onPress: () => void;
  className: string;
}) {
  const {t} = useTranslation('core');
  return (
    <Pressable
      accessibilityRole="button"
      accessibilityLabel={t($ => $.core.casting.castToTv)}
      onPress={onPress}
      className={className}
    >
      {/* Only what the button draws, as iOS hides a view that's fully transparent from VoiceOver */}
      <View
        className={`size-touch-target items-center justify-center rounded-full bg-neutral-800/70 ${isShown ? '' : 'opacity-0'}`}
      >
        {/* Lucide's, as in the web app */}
        <Svg
          width={22}
          height={22}
          viewBox="0 0 24 24"
          fill="none"
          stroke="white"
          strokeWidth={2}
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <Path d="M2 8V6a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-6" />
          <Path d="M2 12a9 9 0 0 1 8 8" />
          <Path d="M2 16a5 5 0 0 1 4 4" />
          <Path d="M2 20h.01" />
        </Svg>
      </View>
    </Pressable>
  );
}
