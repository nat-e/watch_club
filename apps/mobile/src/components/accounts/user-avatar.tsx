import type {UserSummary} from '@watchclub/api';
import {avatarColor} from '@watchclub/core/accounts/avatars';
import {profilePicturePath} from '@watchclub/core/accounts/profile-pictures';
import {Image} from 'expo-image';
import {SymbolView} from 'expo-symbols';
import {StyleSheet, Text, View} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {useSession} from '@/session';

/** The classes of an avatar and of its initial, and the size of a deleted User's symbol, by size. */
const SIZES = {
  sm: {avatar: 'size-5', initial: 'text-xs', symbol: 12},
  default: {avatar: 'size-7', initial: 'text-sm', symbol: 16},
  lg: {avatar: 'size-10', initial: 'text-lg', symbol: 24},
};

/**
 * A User's avatar: their Profile Picture, or their initial in white on their own color without one
 * and until it loads. It's blank once they're deleted. Screen readers skip it: the text beside it
 * names them.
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
        <>
          <Text className={`font-semibold text-white ${SIZES[size].initial}`}>
            {/* Usernames are lowercase ASCII, so their first character is a letter or digit */}
            {user.username.slice(0, 1).toUpperCase()}
          </Text>
          {user.profile_picture_id !== null && (
            <ProfilePicture profilePictureId={user.profile_picture_id} />
          )}
        </>
      )}
    </View>
  );
}

/**
 * A Profile Picture, which fills the avatar it's in. It's downloaded with the User's session, and
 * the device then keeps it: a new picture has a new ID.
 */
function ProfilePicture({profilePictureId}: {profilePictureId: string}) {
  const {instanceUrl, token} = useSession().session;
  // They go away while the User signs out, before the screens do
  if (instanceUrl === null || token === null) {
    return null;
  }
  const url = `${instanceUrl}${profilePicturePath(profilePictureId)}`;
  return (
    <Image
      source={{
        uri: url,
        // biome-ignore lint/style/useNamingConvention: the HTTP header's name
        headers: {Authorization: `Bearer ${token}`},
        cacheKey: url,
      }}
      // Clears the last picture at once when a list draws another User in this view
      recyclingKey={url}
      contentFit="cover"
      style={StyleSheet.absoluteFill}
    />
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
