import {UPLOADED_PICTURE_SIZE} from '@watchclub/core/accounts/profile-pictures';
import {ZoomInIcon, ZoomOutIcon} from 'lucide-react';
import {type ComponentProps, useEffect, useRef, useState} from 'react';
import Cropper, {type Area} from 'react-easy-crop';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {Button} from '@/components/ui/button';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {FieldError} from '@/components/ui/field';

const MAX_ZOOM = 4;
/** The factor by which each press of a zoom button multiplies or divides the zoom */
const ZOOM_BUTTON_FACTOR = 1.25;
/** The distance, in pixels, that each press of an arrow key moves the picture */
const ARROW_KEY_STEP = 10;
const JPEG_QUALITY = 0.9;

/**
 * The dialog that crops the picture a User picked in a circle: they move it and zoom it, then
 * `onSave` gets the circle's square as a JPEG. It stays open and locked while it's saved, for the
 * caller to close.
 */
export function CropPictureDialog({
  picture,
  error,
  onSave,
  onClose,
  finalFocus,
}: {
  /** The picture, already decoded */
  picture: HTMLImageElement;
  /** The reason the last save failed, if it did */
  error?: string;
  /** Saves the crop, and returns once it's saved or `error` says why it isn't */
  onSave: (crop: Blob) => Promise<void>;
  onClose: () => void;
  finalFocus: ComponentProps<typeof DialogContent>['finalFocus'];
}) {
  const {t} = useTranslation(['web', 'core']);
  const [position, setPosition] = useState({x: 0, y: 0});
  const [zoom, setZoom] = useState(1);
  const [isSaving, setIsSaving] = useState(false);
  const cropArea = useRef<Area>(null);
  const isOpen = useRef(false);
  useEffect(() => {
    isOpen.current = true;
    return () => {
      isOpen.current = false;
    };
  }, []);

  function zoomTo(newZoom: number) {
    setZoom(Math.min(Math.max(newZoom, 1), MAX_ZOOM));
  }

  async function saveCrop() {
    if (cropArea.current === null) {
      return;
    }
    setIsSaving(true);
    try {
      const crop = await cropToJpeg(picture, cropArea.current);
      // Closing the dialog before the save starts cancels it
      if (isOpen.current) {
        await onSave(crop);
      }
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
    } finally {
      setIsSaving(false);
    }
  }

  return (
    <Dialog
      open
      onOpenChange={shouldOpen => {
        if (!shouldOpen) {
          onClose();
        }
      }}
    >
      {/* Fades in without growing: the cropper measures itself as it opens */}
      <DialogContent finalFocus={finalFocus} className="[--tw-enter-scale:1]! sm:max-w-sm">
        <DialogHeader>
          <DialogTitle>{t($ => $.web.profilePicture.cropTitle)}</DialogTitle>
          <DialogDescription>{t($ => $.web.profilePicture.cropDescription)}</DialogDescription>
        </DialogHeader>
        {/* Locked while saving */}
        <div
          inert={isSaving}
          className="flex min-w-0 flex-col gap-4 transition-opacity inert:opacity-40"
        >
          <div className="relative aspect-square overflow-hidden rounded-lg bg-black">
            <Cropper
              image={picture.src}
              crop={position}
              onCropChange={setPosition}
              zoom={zoom}
              onZoomChange={setZoom}
              maxZoom={MAX_ZOOM}
              aspect={1}
              cropShape="round"
              objectFit="cover"
              showGrid={false}
              keyboardStep={ARROW_KEY_STEP}
              onCropAreaChange={(_percentages, pixels) => {
                cropArea.current = pixels;
              }}
              classes={{
                cropAreaClassName: 'focus-visible:-outline-offset-2',
                // Shows what's transparent on white, as it's saved
                mediaClassName: 'bg-white',
              }}
              cropperProps={{
                role: 'group',
                'aria-label': t($ => $.web.profilePicture.moveWithArrows),
              }}
            />
          </div>
          <div className="flex items-center gap-2">
            <Button
              variant="ghost"
              size="icon"
              aria-label={t($ => $.web.profilePicture.zoomOut)}
              title={t($ => $.web.profilePicture.zoomOut)}
              onClick={() => {
                zoomTo(zoom / ZOOM_BUTTON_FACTOR);
              }}
            >
              <ZoomOutIcon />
            </Button>
            <input
              type="range"
              min={1}
              max={MAX_ZOOM}
              step={0.01}
              value={zoom}
              onChange={event => {
                setZoom(event.target.valueAsNumber);
              }}
              aria-label={t($ => $.web.profilePicture.zoom)}
              aria-valuetext={t($ => $.web.profilePicture.zoomPercent, {
                percent: Math.round(zoom * 100),
              })}
              className="min-w-0 flex-1 accent-primary"
            />
            <Button
              variant="ghost"
              size="icon"
              aria-label={t($ => $.web.profilePicture.zoomIn)}
              title={t($ => $.web.profilePicture.zoomIn)}
              onClick={() => {
                zoomTo(zoom * ZOOM_BUTTON_FACTOR);
              }}
            >
              <ZoomInIcon />
            </Button>
          </div>
        </div>
        <FieldError>{error}</FieldError>
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <Button
            disabled={isSaving}
            // Or the focus would leave the button once pressed
            focusableWhenDisabled
            className="data-disabled:pointer-events-none data-disabled:opacity-40"
            onClick={() => {
              void saveCrop();
            }}
          >
            {isSaving ? t($ => $.web.profilePicture.saving) : t($ => $.web.profilePicture.save)}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** Draws the area of the picture as a square JPEG of the size the apps upload. */
async function cropToJpeg(picture: HTMLImageElement, area: Area): Promise<Blob> {
  const canvas = document.createElement('canvas');
  canvas.width = UPLOADED_PICTURE_SIZE;
  canvas.height = UPLOADED_PICTURE_SIZE;
  const context = canvas.getContext('2d');
  if (context === null) {
    throw new Error('the browser has no canvas to crop the picture with');
  }

  // A JPEG has no transparency: without this, it would turn black
  context.fillStyle = 'white';
  context.fillRect(0, 0, canvas.width, canvas.height);
  context.imageSmoothingQuality = 'high';
  context.drawImage(
    picture,
    area.x,
    area.y,
    area.width,
    area.height,
    0,
    0,
    canvas.width,
    canvas.height,
  );

  const {promise, resolve, reject} = Promise.withResolvers<Blob>();
  canvas.toBlob(
    blob => {
      if (blob === null) {
        reject(new Error("the browser couldn't write the JPEG"));
      } else {
        resolve(blob);
      }
    },
    'image/jpeg',
    JPEG_QUALITY,
  );
  return promise;
}
