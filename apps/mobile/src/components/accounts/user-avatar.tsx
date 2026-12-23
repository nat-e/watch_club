import type {UserSummary} from '@watchclub/api';
import {avatarColor} from '@watchclub/core/accounts/avatars';
import {SymbolView} from 'expo-symbols';
import {Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';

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
