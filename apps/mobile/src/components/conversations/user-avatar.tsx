import type {UserSummary} from '@watchclub/api';
import {SymbolView} from 'expo-symbols';
import {Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';

/**
 * The colors of avatars, as in the web app's and the Phoenix app's: each User keeps one, which
 * tells them apart. Raw palette colors, rather than the theme's tokens.
 */
const AVATAR_COLORS = [
  'bg-blue-500',
  'bg-emerald-500',
  'bg-amber-500',
  'bg-red-500',
  'bg-violet-500',
  'bg-cyan-500',
  'bg-lime-500',
  'bg-orange-500',
  'bg-pink-500',
  'bg-indigo-500',
  'bg-teal-500',
  'bg-purple-500',
  'bg-green-500',
  'bg-rose-500',
  'bg-sky-500',
  'bg-lime-600',
  'bg-red-600',
  'bg-violet-600',
  'bg-emerald-600',
  'bg-amber-600',
];

/** Returns the color of the avatar of the User with this ID, the same as in the web app. */
function avatarColor(userId: string): string {
  let hash = 0;
  for (const character of userId) {
    hash = (hash * 31 + (character.codePointAt(0) ?? 0)) % 2_147_483_647;
  }
  return AVATAR_COLORS[hash % AVATAR_COLORS.length] ?? 'bg-blue-500';
}

/**
 * A User's avatar: their initial in white on their own color, or a blank one once they're deleted.
 * Screen readers skip it: the text beside it names them.
 */
export function UserAvatar({
  user,
  size = 'default',
}: {
  /** The User, or null once they're deleted */
  user: UserSummary | null;
  size?: 'default' | 'sm';
}) {
  const subtleForeground = String(useCSSVariable('--color-subtle-foreground'));
  const sizeClassName = size === 'sm' ? 'size-5' : 'size-7';
  return (
    <View
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      className={`${sizeClassName} items-center justify-center overflow-hidden rounded-full border border-background ${user === null ? 'bg-muted' : avatarColor(user.id)}`}
    >
      {user === null ? (
        <SymbolView
          name={{ios: 'person.fill', android: 'person'}}
          tintColor={subtleForeground}
          size={size === 'sm' ? 12 : 16}
        />
      ) : (
        <Text className={`font-semibold text-white ${size === 'sm' ? 'text-xs' : 'text-sm'}`}>
          {/* Usernames are lowercase ASCII, so their first character is a letter or digit */}
          {user.username.slice(0, 1).toUpperCase()}
        </Text>
      )}
    </View>
  );
}
