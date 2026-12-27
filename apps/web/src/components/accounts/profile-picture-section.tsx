import {useMutation} from '@tanstack/react-query';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {
  removeProfilePictureMutation,
  saveProfilePictureMutation,
  useSaveProfilePictureError,
} from '@watchclub/core/accounts/profile-pictures';
import {cn} from 'cn';
import {CameraIcon, Trash2Icon, UploadIcon} from 'lucide-react';
import {type ComponentProps, useEffect, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {CropPictureDialog} from '@/components/accounts/crop-picture-dialog';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {Button} from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';

/**
 * The User's avatar and Username, at the top of Settings. The camera button picks a picture, which
 * opens in a dialog to crop it, and removes the one they have.
 */
export function ProfilePictureSection() {
  const {t} = useTranslation('core');
  const user = useCurrentUser();
  const saveError = useSaveProfilePictureError();
  // Here rather than in the dialog, so that closing it doesn't stop a save
  const save = useMutation(saveProfilePictureMutation);
  const remove = useMutation(removeProfilePictureMutation);
  const isBusy = save.isPending || remove.isPending;

  const [pickedPicture, setPickedPicture] = useState<HTMLImageElement | null>(null);
  // The picture in the dialog, for a save that ends once it's closed or shows another one
  const shownPicture = useRef<HTMLImageElement>(null);
  // The last file picked, until Settings closes
  const lastFile = useRef<File>(null);
  useEffect(
    () => () => {
      lastFile.current = null;
      if (shownPicture.current !== null) {
        URL.revokeObjectURL(shownPicture.current.src);
        shownPicture.current = null;
      }
    },
    [],
  );

  const fileInput = useRef<HTMLInputElement>(null);
  const cameraButton = useRef<HTMLButtonElement>(null);
  const hasPicture = user.profile_picture_id !== null;
  const hadPicture = useRef(hasPicture);
  // The first picture and its removal swap the camera button for another, which loses the focus
  useEffect(() => {
    if (hadPicture.current === hasPicture) {
      return;
    }
    hadPicture.current = hasPicture;
    if (document.activeElement === document.body) {
      cameraButton.current?.focus();
    }
  }, [hasPicture]);

  function pickFile() {
    fileInput.current?.click();
  }

  /** Opens the crop dialog on this picture, or closes it, and frees the picture it showed. */
  function showInDialog(picture: HTMLImageElement | null) {
    if (shownPicture.current !== null) {
      URL.revokeObjectURL(shownPicture.current.src);
    }
    shownPicture.current = picture;
    setPickedPicture(picture);
  }

  /** Opens the crop dialog, once sure that the browser can show the file. */
  async function openFile(file: File) {
    lastFile.current = file;
    const picture = new Image();
    picture.src = URL.createObjectURL(file);
    let isReadable = true;
    try {
      await picture.decode();
    } catch {
      isReadable = false;
    }

    // Settings closed, or the User picked another file, while this one loaded
    const isOutdated = lastFile.current !== file;
    if (isOutdated || !isReadable) {
      URL.revokeObjectURL(picture.src);
      if (!isOutdated) {
        toast.error(t($ => $.core.profilePicture.unreadable));
      }
      return;
    }
    save.reset();
    showInDialog(picture);
  }

  /** Saves the crop of the picture, and says so. Never throws: the dialog or a toast shows the error. */
  async function savePicture(picture: HTMLImageElement, crop: Blob) {
    try {
      await save.mutateAsync({userId: user.id, picture: crop});
    } catch (error) {
      // The dialog shows the error itself while it's open
      if (shownPicture.current !== picture) {
        toast.error(saveError(error));
      }
      return;
    }
    toast.success(t($ => $.core.profilePicture.saved));
    if (shownPicture.current === picture) {
      showInDialog(null);
    }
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

  return (
    <section className="flex items-center gap-4">
      <input
        ref={fileInput}
        type="file"
        accept="image/*"
        hidden
        onChange={event => {
          const [file] = event.target.files ?? [];
          // So that picking the same file again is a change too
          event.target.value = '';
          if (file) {
            void openFile(file);
          }
        }}
      />
      <div className="relative shrink-0">
        <UserAvatar user={user} size="xl" />
        <div className="absolute -right-1 -bottom-1">
          {hasPicture ? (
            <PictureMenu
              ref={cameraButton}
              isDisabled={isBusy}
              onUpload={pickFile}
              onRemove={() => {
                void removePicture();
              }}
            />
          ) : (
            <CameraButton
              ref={cameraButton}
              label={t($ => $.core.profilePicture.upload)}
              aria-disabled={isBusy}
              onClick={() => {
                if (!isBusy) {
                  pickFile();
                }
              }}
            />
          )}
        </div>
      </div>
      <div className="flex min-w-0 flex-col">
        <h2 className="truncate font-heading text-2xl font-semibold">{user.username}</h2>
        {user.is_instance_administrator && (
          <p className="truncate text-sm text-muted-foreground">
            {t($ => $.core.user.instanceAdministrator)}
          </p>
        )}
      </div>
      {pickedPicture !== null && (
        <CropPictureDialog
          key={pickedPicture.src}
          picture={pickedPicture}
          error={save.isError ? saveError(save.error) : undefined}
          onSave={crop => savePicture(pickedPicture, crop)}
          onClose={() => {
            showInDialog(null);
          }}
          finalFocus={cameraButton}
        />
      )}
    </section>
  );
}

/** The camera button of a User with a picture: a menu to upload another one, or remove it. */
function PictureMenu({
  ref,
  isDisabled,
  onUpload,
  onRemove,
}: {
  ref: ComponentProps<typeof Button>['ref'];
  isDisabled: boolean;
  onUpload: () => void;
  onRemove: () => void;
}) {
  const {t} = useTranslation('core');
  const [isOpen, setIsOpen] = useState(false);
  return (
    <DropdownMenu
      open={isOpen}
      onOpenChange={shouldOpen => {
        setIsOpen(shouldOpen && !isDisabled);
      }}
    >
      <DropdownMenuTrigger
        ref={ref}
        render={
          <CameraButton label={t($ => $.core.profilePicture.change)} aria-disabled={isDisabled} />
        }
      />
      <DropdownMenuContent className="w-auto">
        <DropdownMenuItem onClick={onUpload}>
          <UploadIcon />
          {t($ => $.core.profilePicture.upload)}
        </DropdownMenuItem>
        <DropdownMenuItem variant="destructive" onClick={onRemove}>
          <Trash2Icon />
          {t($ => $.core.profilePicture.remove)}
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/**
 * The round button on the avatar's corner. `aria-disabled` rather than `disabled` keeps the focus on
 * it while a picture is saved.
 */
function CameraButton({
  label,
  className,
  ...props
}: {label: string} & Omit<ComponentProps<typeof Button>, 'disabled' | 'children'>) {
  return (
    <Button
      {...props}
      variant="secondary"
      size="icon-sm"
      className={cn(
        'rounded-full ring-2 ring-background aria-disabled:cursor-progress aria-disabled:text-disabled-foreground pointer-coarse:size-touch-target',
        className,
      )}
      aria-label={label}
      title={label}
    >
      <CameraIcon />
    </Button>
  );
}
