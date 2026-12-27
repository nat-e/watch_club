import {ListItem, Text} from '@expo/ui';
import {useMutation} from '@tanstack/react-query';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  removeProfilePictureMutation,
  saveProfilePictureMutation,
  UPLOADED_PICTURE_SIZE,
  useSaveProfilePictureError,
} from '@watchclub/core/accounts/profile-pictures';
import type * as expoImageManipulator from 'expo-image-manipulator';
import type * as expoImagePicker from 'expo-image-picker';
import {type ReactNode, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {toast} from 'sonner-native';
import {useCSSVariable} from 'uniwind';

const JPEG_QUALITY = 0.9;
/**
 * The largest side, in pixels, of a PNG to upload: the size the server makes pictures. At
 * `UPLOADED_PICTURE_SIZE`, a PNG with 16 bits per channel could go over the server's 2 MB.
 */
const UPLOADED_PNG_SIZE = 256;

/** A photo that the User picked and cropped. */
interface CroppedPhoto {
  uri: string;
  isPng: boolean;
}

/** The failure to open the phone's photos because the User doesn't let WatchClub use them. */
class PhotosRefusedError extends Error {
  override readonly name = 'PhotosRefusedError';
}

/** The failure to read or crop the photo that the User picked. */
class UnreadablePhotoError extends Error {
  override readonly name = 'UnreadablePhotoError';
}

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
  // From the picker's opening to the end of the save
  const [isChanging, setIsChanging] = useState(false);
  // Stops a second press, on either row, that comes before they're drawn disabled
  const isBusyNow = useRef(false);
  const isBusy = isChanging || save.isPending || remove.isPending;

  async function changePicture() {
    if (isBusyNow.current) {
      return;
    }
    isBusyNow.current = true;
    setIsChanging(true);
    try {
      await pickAndSavePicture();
    } finally {
      isBusyNow.current = false;
      setIsChanging(false);
    }
  }

  async function pickAndSavePicture() {
    let picture: Uint8Array;
    try {
      const photo = await pickCroppedPhoto();
      if (photo === null) {
        return;
      }
      picture = await readAsUpload(photo);
    } catch (error) {
      toast.error(pickError(error));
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

  /** Returns the message for a photo that couldn't be picked or read. */
  function pickError(error: unknown): string {
    if (error instanceof PhotosRefusedError) {
      return t($ => $.mobile.you.photosRefused);
    }
    if (error instanceof UnreadablePhotoError) {
      return t($ => $.core.profilePicture.unreadable);
    }
    return t($ => $.core.errors.somethingWentWrong);
  }

  async function removePicture() {
    if (isBusyNow.current) {
      return;
    }
    isBusyNow.current = true;
    try {
      await remove.mutateAsync({userId: user.id});
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
      return;
    } finally {
      isBusyNow.current = false;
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
 * Opens the phone's photos, then its crop screen, and returns the cropped photo, or null when the
 * User cancels.
 */
async function pickCroppedPhoto(): Promise<CroppedPhoto | null> {
  // Only loaded here, as the TV build doesn't have it. Not with `import()`, which fails in
  // development under react-native-tvos
  // TODO: load both modules with `import()`, without the `biome-ignore`, once Expo releases a fix for
  // https://github.com/expo/expo/issues/43627, such as https://github.com/expo/expo/pull/50785
  // biome-ignore lint/style/noCommonJs: see above
  const imagePicker: typeof expoImagePicker = require('expo-image-picker');
  let result: expoImagePicker.ImagePickerResult;
  try {
    result = await imagePicker.launchImageLibraryAsync({
      mediaTypes: ['images'],
      allowsEditing: true,
      aspect: [1, 1],
      shape: 'oval',
    });
  } catch (error) {
    const {status} = await imagePicker.getMediaLibraryPermissionsAsync();
    if (status === imagePicker.PermissionStatus.DENIED) {
      throw new PhotosRefusedError('the User refused access to their photos', {cause: error});
    }
    throw error;
  }

  const photo = result.assets?.[0];
  if (photo === undefined) {
    return null;
  }
  return {
    uri: photo.uri,
    isPng: photo.mimeType === 'image/png' || photo.uri.toLowerCase().endsWith('.png'),
  };
}

/**
 * Returns the photo as the image to upload: its center square, no larger than the apps upload, as a
 * crop from a 50-megapixel camera would go over the server's limits.
 */
async function readAsUpload(photo: CroppedPhoto): Promise<Uint8Array> {
  // Loaded here for the same reason as the picker
  // biome-ignore lint/style/noCommonJs: see above
  const imageManipulator: typeof expoImageManipulator = require('expo-image-manipulator');
  const {ImageManipulator, SaveFormat} = imageManipulator;
  const maxSide = photo.isPng ? UPLOADED_PNG_SIZE : UPLOADED_PICTURE_SIZE;

  // Decoded photos, which take too much memory to wait for the garbage collector
  let loading: expoImageManipulator.ImageManipulatorContext | undefined;
  let loaded: expoImageManipulator.ImageRef | undefined;
  let edits: expoImageManipulator.ImageManipulatorContext | undefined;
  let picture: expoImageManipulator.ImageRef | undefined;
  try {
    try {
      // Decoded first, as the picker doesn't always know the photo's size
      loading = ImageManipulator.manipulate(photo.uri);
      loaded = await loading.renderAsync();
      const {width, height} = loaded;
      const side = Math.min(width, height);

      edits = ImageManipulator.manipulate(loaded);
      if (width !== height) {
        edits.crop({
          originX: Math.floor((width - side) / 2),
          originY: Math.floor((height - side) / 2),
          width: side,
          height: side,
        });
      }
      if (side > maxSide) {
        edits.resize({width: maxSide, height: maxSide});
      }
      picture = await edits.renderAsync();
    } catch (error) {
      throw new UnreadablePhotoError("the photo can't be read", {cause: error});
    }

    // The crop screen keeps a PNG a PNG, which can be transparent: the server puts it on white, while
    // Android's JPEG would turn it black
    const format = photo.isPng ? SaveFormat.PNG : SaveFormat.JPEG;
    const {uri} = await picture.saveAsync({format, compress: JPEG_QUALITY});

    // Not `blob()`, which warns that `expo-blob` is missing
    const response = await fetch(uri);
    return await response.bytes();
  } finally {
    loading?.release();
    loaded?.release();
    edits?.release();
    picture?.release();
  }
}
