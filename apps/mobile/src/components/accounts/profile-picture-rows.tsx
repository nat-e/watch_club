import {ListItem, Text} from '@expo/ui';
import {useMutation} from '@tanstack/react-query';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  removeProfilePictureMutation,
  saveProfilePictureMutation,
  UPLOADED_PICTURE_SIZE,
  useSaveProfilePictureError,
} from '@watchclub/core/accounts/profile-pictures';
import type {ReactNode} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';

const JPEG_QUALITY = 0.9;

/**
 * Returns the rows of a `FieldGroup.Section` that change the User's Profile Picture: one picks a
 * picture from their photos and crops it, and one removes theirs, if any. None on a TV, which has no
 * photos to pick. Rows rather than a component, as Android's section only draws the rows it's given
 * directly.
 */
export function useProfilePictureRows(): ReactNode {
  const {t} = useTranslation(['mobile', 'core']);
  const user = useCurrentUser();
  const saveError = useSaveProfilePictureError();
  const save = useMutation(saveProfilePictureMutation);
  const remove = useMutation(removeProfilePictureMutation);
  const destructive = useCSSVariable('--color-destructive');
  const isBusy = save.isPending || remove.isPending;

  async function changePicture() {
    let croppedPhotoUri: string | null;
    try {
      croppedPhotoUri = await pickCroppedPhoto();
    } catch {
      toast.error(t($ => $.mobile.you.photosRefused));
      return;
    }
    if (croppedPhotoUri === null) {
      return;
    }

    let picture: Uint8Array;
    try {
      picture = await readAsUpload(croppedPhotoUri);
    } catch {
      toast.error(t($ => $.core.profilePicture.unreadable));
      return;
    }

    try {
      await save.mutateAsync({userId: user.id, picture});
    } catch (error) {
      toast.error(saveError(error));
      return;
    }
    toast.success(t($ => $.core.profilePicture.saved));
  }

  async function removePicture() {
    try {
      await remove.mutateAsync({userId: user.id});
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
      return;
    }
    toast.success(t($ => $.core.profilePicture.removed));
  }

  if (Platform.isTV) {
    return null;
  }
  const hasPicture = user.profile_picture_id !== null;
  return (
    <>
      <ListItem
        onPress={
          isBusy
            ? undefined
            : () => {
                void changePicture();
              }
        }
      >
        {hasPicture ? t($ => $.core.profilePicture.change) : t($ => $.core.profilePicture.upload)}
      </ListItem>
      {hasPicture && (
        <ListItem
          onPress={
            isBusy
              ? undefined
              : () => {
                  void removePicture();
                }
          }
        >
          <Text textStyle={{color: String(destructive)}}>
            {t($ => $.core.profilePicture.remove)}
          </Text>
        </ListItem>
      )}
    </>
  );
}

/**
 * Opens the phone's photos, then its crop screen, and returns the URI of the cropped photo, or null
 * when the User cancels.
 */
async function pickCroppedPhoto(): Promise<string | null> {
  // Only loaded here, as the TV build doesn't have it
  const {launchImageLibraryAsync} = await import('expo-image-picker');
  const {assets} = await launchImageLibraryAsync({
    mediaTypes: ['images'],
    allowsEditing: true,
    aspect: [1, 1],
    shape: 'oval',
  });
  return assets?.[0]?.uri ?? null;
}

/**
 * Returns the photo as the image to upload: its center square, no larger than the apps upload, as a
 * crop from a 50-megapixel camera would go over the server's limits.
 */
async function readAsUpload(photoUri: string): Promise<Uint8Array> {
  const {ImageManipulator, SaveFormat} = await import('expo-image-manipulator');
  // Decoded first, as the picker doesn't always know the photo's size
  const photo = await ImageManipulator.manipulate(photoUri).renderAsync();
  const side = Math.min(photo.width, photo.height);

  const edits = ImageManipulator.manipulate(photo);
  if (photo.width !== photo.height) {
    edits.crop({
      originX: Math.floor((photo.width - side) / 2),
      originY: Math.floor((photo.height - side) / 2),
      width: side,
      height: side,
    });
  }
  if (side > UPLOADED_PICTURE_SIZE) {
    edits.resize({width: UPLOADED_PICTURE_SIZE, height: UPLOADED_PICTURE_SIZE});
  }
  const picture = await edits.renderAsync();
  // The crop screen keeps a PNG a PNG, which can be transparent: the server puts it on white, while
  // Android's JPEG would turn it black
  const format = photoUri.endsWith('.png') ? SaveFormat.PNG : SaveFormat.JPEG;
  const {uri} = await picture.saveAsync({format, compress: JPEG_QUALITY});

  // Not `blob()`, which warns that `expo-blob` is missing
  const response = await fetch(uri);
  return response.bytes();
}
