import type {UserSummary} from '@watchclub/api';
import {avatarColor} from '@watchclub/core/accounts/avatars';
import {SymbolView} from 'expo-symbols';
import {Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';

/** The classes of an avatar and of its initial, and the size of a deleted User's symbol, by size. */
const SIZES = {
  sm: {avatar: 'size-5', initial: 'text-xs', symbol: 12},
  default: {avatar: 'size-7', initial: 'text-sm', symbol: 16},
  lg: {avatar: 'size-10', initial: 'text-lg', symbol: 24},
};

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
  size?: 'default' | 'sm' | 'lg';
}) {
  const subtleForeground = String(useCSSVariable('--color-subtle-foreground'));
  return (
    <View
      accessibilityElementsHidden
      importantForAccessibility="no-hide-descendants"
      className={`${SIZES[size].avatar} items-center justify-center overflow-hidden rounded-full border border-background ${user === null ? 'bg-muted' : avatarColor(user.id)}`}
    >
      {user === null ? (
        <SymbolView
          name={{ios: 'person.fill', android: 'person'}}
          tintColor={subtleForeground}
          size={SIZES[size].symbol}
        />
      ) : (
        <Text className={`font-semibold text-white ${SIZES[size].initial}`}>
          {/* Usernames are lowercase ASCII, so their first character is a letter or digit */}
          {user.username.slice(0, 1).toUpperCase()}
        </Text>
      )}
    </View>
  );
}

/**
 * Small avatars of several Users, overlapping, such as those who have a Playlist. Their border is
 * the background's color, which sets them apart.
 */
export function UserAvatars({users}: {users: readonly UserSummary[]}) {
  return (
    <View className="flex-row">
      {users.map((user, index) => (
        <View key={user.id} className={index > 0 ? '-ml-1.5' : undefined}>
          <UserAvatar user={user} size="sm" />
        </View>
      ))}
    </View>
  );
}
