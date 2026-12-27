import type {UserSummary} from '@watchclub/api';
import {profilePicturePath} from '@watchclub/core/accounts/profile-pictures';
import {useUserName} from '@watchclub/core/accounts/users';
import {cn} from 'cn';
import {UserRoundIcon} from 'lucide-react';
import {Avatar, AvatarFallback, AvatarImage} from '@/components/ui/avatar';

/**
 * A User's avatar: their Profile Picture, or their initial in white on their own color without one
 * and until it loads. It's blank once they're deleted. Screen readers skip it: the text beside it
 * names them.
 */
export function UserAvatar({
  user,
  size = 'default',
  showsNameOnHover = true,
  className,
}: {
  /** The User, or null once they're deleted */
  user: UserSummary | null;
  size?: 'default' | 'sm' | 'lg' | 'xl';
  /** Whether hovering it shows the User's name, unless what holds it already does */
  showsNameOnHover?: boolean;
  className?: string;
}) {
  const userName = useUserName();
  return (
    <Avatar
      size={size}
      title={showsNameOnHover ? userName(user) : undefined}
      aria-hidden="true"
      className={className}
    >
      {user === null ? (
        // A deleted User has no color
        <AvatarFallback userId="" className="bg-muted">
          <UserRoundIcon className="size-[60%] text-subtle-foreground" />
        </AvatarFallback>
      ) : (
        <>
          {user.profile_picture_id !== null && (
            <AvatarImage src={profilePicturePath(user.profile_picture_id)} alt="" />
          )}
          <AvatarFallback userId={user.id}>
            {/* Usernames are lowercase ASCII, so their first character is a letter or digit */}
            {user.username.slice(0, 1).toUpperCase()}
          </AvatarFallback>
        </>
      )}
    </Avatar>
  );
}

/**
 * Small avatars of several Users, overlapping, such as those who have a Playlist. Their ring is the
 * surface they're on, which sets them apart.
 */
export function UserAvatars({
  users,
  ring,
  className,
}: {
  users: readonly UserSummary[];
  ring: 'ring-background' | 'ring-card';
  className?: string;
}) {
  return (
    <span className={cn('inline-flex shrink-0 items-center -space-x-1.5', className)}>
      {users.map(user => (
        <UserAvatar key={user.id} user={user} size="sm" className={cn('ring-2', ring)} />
      ))}
    </span>
  );
}
