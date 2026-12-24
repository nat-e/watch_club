import {Radio} from '@base-ui/react/radio';
import {useNavigate} from '@tanstack/react-router';
import {
  type PlayPress,
  usePlayPress,
  useVersionChoice,
  type VersionOption,
} from '@watchclub/core/playback/versions';
import {PlayIcon} from 'lucide-react';
import {type ReactNode, type Ref, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {Button} from '@/components/ui/button';
import {Dialog, DialogContent, DialogHeader, DialogTitle} from '@/components/ui/dialog';
import {RadioGroup} from '@/components/ui/radio-group';

/**
 * Whatever plays a Media when pressed: `render` draws it, such as a button or a picture. A press
 * opens the Player or, when the Media has several Versions, a pop-up where the User picks one first.
 */
export function PlayButton({
  mediaId,
  render,
}: {
  mediaId: string;
  render: (press: PlayPress) => ReactNode;
}) {
  const navigate = useNavigate();
  const [isChoosing, setIsChoosing] = useState(false);
  // The button can move on to another Media behind the pop-up, such as the next Episode's
  const [pressedMediaId, setPressedMediaId] = useState(mediaId);
  const playRef = useRef<HTMLButtonElement>(null);

  const openPlayer = (mediaFileId: string) => {
    void navigate({to: '/watch/$id', params: {id: mediaFileId}});
  };
  const press = usePlayPress(mediaId, {
    openPlayer,
    chooseVersion: chosenMediaId => {
      setPressedMediaId(chosenMediaId);
      setIsChoosing(true);
    },
    onFailed: message => {
      toast.error(message);
    },
  });

  return (
    <>
      {render(press)}
      <Dialog open={isChoosing} onOpenChange={setIsChoosing}>
        {/* On Play, so that Enter keeps the suggested Version */}
        <DialogContent initialFocus={playRef} className="gap-4">
          <VersionPicker mediaId={pressedMediaId} playRef={playRef} onPlay={openPlayer} />
        </DialogContent>
      </Dialog>
    </>
  );
}

/**
 * The Versions to select from, the suggested one at first, and Play, which plays the selected one.
 * They're there as the pop-up opens, with the answer to the press: unlike the mobile app's sheet,
 * nothing opens it without them.
 */
function VersionPicker({
  mediaId,
  playRef,
  onPlay,
}: {
  mediaId: string;
  playRef: Ref<HTMLButtonElement>;
  onPlay: (mediaFileId: string) => void;
}) {
  const {t} = useTranslation('core');
  const choice = useVersionChoice(mediaId);
  if (choice.status !== 'ready') {
    return null;
  }

  const {options, selectedId, select, playLabel} = choice;

  return (
    <>
      <DialogHeader className="pr-8">
        <DialogTitle>{t($ => $.core.player.chooseVersion)}</DialogTitle>
      </DialogHeader>
      {/* Scrolls on its own, so that Play stays in view, with room for the focus ring */}
      <div className="-m-1 max-h-[60svh] overflow-y-auto p-1">
        <RadioGroup
          aria-label={t($ => $.core.player.chooseVersion)}
          value={selectedId}
          onValueChange={mediaFileId => {
            select(mediaFileId);
          }}
          className="gap-related"
        >
          {options.map(option => (
            <VersionRadio key={option.mediaFileId} option={option} />
          ))}
        </RadioGroup>
      </div>
      <Button
        ref={playRef}
        size="lg"
        emphasis
        className="w-full"
        onClick={() => {
          onPlay(selectedId);
        }}
      >
        <PlayIcon />
        {playLabel}
      </Button>
    </>
  );
}

/** A Version to select, with what tells it from the others. */
function VersionRadio({option}: {option: VersionOption}) {
  const {mediaFileId, name, size, audioLanguages, fileName} = option;
  return (
    <Radio.Root
      value={mediaFileId}
      className="group flex cursor-pointer items-center gap-3 rounded-control border px-4 py-3 text-left outline-none hover:bg-accent focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring data-checked:border-primary data-checked:bg-secondary"
    >
      <span className="grid size-4 shrink-0 place-items-center rounded-full border border-input group-data-checked:border-primary">
        <Radio.Indicator className="size-2 rounded-full bg-primary" />
      </span>
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="flex items-baseline justify-between gap-2">
          <span className="font-semibold">{name}</span>
          <span className="text-sm text-muted-foreground tabular-nums">{size}</span>
        </span>
        {audioLanguages !== '' && <span className="text-sm">{audioLanguages}</span>}
        <span className="text-xs wrap-anywhere text-muted-foreground">{fileName}</span>
      </span>
    </Radio.Root>
  );
}
