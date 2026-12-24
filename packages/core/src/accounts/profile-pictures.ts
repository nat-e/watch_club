/**
 * The current User's Profile Picture, which both apps pick and crop their own way, and the paths of
 * every User's.
 */
import {mutationOptions, type QueryClient} from '@tanstack/react-query';
import {
  type CurrentUser,
  hasCode,
  removeProfilePicture,
  setProfilePicture,
  type UserId,
} from '@watchclub/api';
import {useTranslation} from 'react-i18next';
import {currentUserQuery, invalidateOtherQueries, updateCurrentUser} from './current-user';

/** The largest side, in pixels, of the square the apps upload, which the server makes smaller. */
export const UPLOADED_PICTURE_SIZE = 512;

/** Returns the path of a Profile Picture on the Instance. */
export function profilePicturePath(profilePictureId: string): string {
  return `/api/profile-pictures/${encodeURIComponent(profilePictureId)}`;
}

// One at a time, so that the last change the User asked for is the one that stays
const PICTURE_CHANGES = {id: 'profilePicture'};

/** A picture to save as a User's. */
interface PictureToSave {
  /** The User who picked it */
  userId: UserId;
  /** The bytes of a JPEG, PNG or WebP image */
  picture: Blob | Uint8Array;
}

/** The mutation that saves the picture as the current User's. Fails once another User signed in. */
export const saveProfilePictureMutation = mutationOptions({
  mutationFn: ({userId, picture}: PictureToSave, {client: queryClient}) =>
    changePicture(queryClient, userId, async () => {
      const {data} = await setProfilePicture({
        // The API client sends the body as it is, and `fetch` also takes a Uint8Array, though the
        // generated type only names Blob
        // biome-ignore lint/nursery/noUnsafeTypeAssertion: see above
        body: picture as Blob,
        throwOnError: true,
      });
      return data;
    }),
  scope: PICTURE_CHANGES,
});

/** The mutation that removes the current User's picture. Fails once another User signed in. */
export const removeProfilePictureMutation = mutationOptions({
  mutationFn: ({userId}: {userId: UserId}, {client: queryClient}) =>
    changePicture(queryClient, userId, async () => {
      const {data} = await removeProfilePicture({throwOnError: true});
      return data;
    }),
  scope: PICTURE_CHANGES,
});

/** Sends a change to the User's picture, then shows the User it returns everywhere. */
async function changePicture(
  queryClient: QueryClient,
  userId: UserId,
  sendChange: () => Promise<CurrentUser>,
): Promise<CurrentUser> {
  // The User may have signed out while an earlier change ran, so the session is someone else's
  if (queryClient.getQueryData(currentUserQuery.queryKey)?.id !== userId) {
    throw new Error('the User who changed this picture signed out');
  }
  const changed = await sendChange();
  await updateCurrentUser(queryClient, changed);
  // Many answers hold the ID of the User's picture, such as Conversations and Playlists
  await invalidateOtherQueries(queryClient);
  return changed;
}

/** Returns the message for a picture that couldn't be saved. */
export function useSaveProfilePictureError(): (error: unknown) => string {
  const {t} = useTranslation('core');
  return error => {
    if (hasCode(error, 'unreadable_image')) {
      return t($ => $.core.profilePicture.unreadable);
    }
    if (hasCode(error, 'payload_too_large')) {
      return t($ => $.core.profilePicture.tooLarge);
    }
    return t($ => $.core.errors.somethingWentWrong);
  };
}
