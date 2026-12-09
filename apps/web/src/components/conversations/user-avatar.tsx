import type {UserSummary} from '@watchclub/api';
import {useUserName} from '@watchclub/core/conversations/conversations';
import {cn} from 'cn';
import {UserRoundIcon} from 'lucide-react';
import {Avatar, AvatarFallback} from '@/components/ui/avatar';

/**
 * A User's avatar, as in the Phoenix app: their initial in white on their own color, or a blank one
 * once they're deleted. Their name shows on hover. Screen readers skip it: the text beside it names
 * them.
 */
export function UserAvatar({
  user,
  size = 'default',
  className,
}: {
  /** The User, or null once they're deleted */
  user: UserSummary | null;
  size?: 'default' | 'sm' | 'lg';
  className?: string;
}) {
  const userName = useUserName();
  return (
    <Avatar size={size} title={userName(user)} aria-hidden="true" className={className}>
      {user === null ? (
        // A deleted User has no color
        <AvatarFallback userId="" className="bg-muted">
          <UserRoundIcon className="size-[60%] text-subtle-foreground" />
        </AvatarFallback>
      ) : (
        <AvatarFallback userId={user.id}>
          {/* Usernames are lowercase ASCII, so their first character is a letter or digit */}
          {user.username.slice(0, 1).toUpperCase()}
        </AvatarFallback>
      )}
    </Avatar>
  );
}

/** The avatars of several Users, overlapping, in a row. */
export function UserAvatars({
  users,
  size = 'sm',
  className,
}: {
  users: readonly UserSummary[];
  size?: 'default' | 'sm';
  className?: string;
}) {
  return (
    <span
      // AvatarGroup's overlap and rings, in a span, as it often sits in a sentence
      className={cn(
        'inline-flex -space-x-1.5 align-middle *:data-[slot=avatar]:ring-2 *:data-[slot=avatar]:ring-background',
        className,
      )}
    >
      {users.map(user => (
        <UserAvatar key={user.id} user={user} size={size} />
      ))}
    </span>
  );
}
