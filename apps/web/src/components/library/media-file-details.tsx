import {useMutation} from '@tanstack/react-query';
import {Link} from '@tanstack/react-router';
import type {MediaFile} from '@watchclub/api';
import type {LanguageLabel} from '@watchclub/core/l10n';
// Through the module, as the panel below has the same name as the details it shows
import * as mediaFiles from '@watchclub/core/library/media-files';
import type {CorrectableTrack} from '@watchclub/core/library/track-corrections';
import {FileSearchIcon, PlayIcon, Trash2Icon, XIcon} from 'lucide-react';
import {type ReactNode, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {MEDIA_TYPE_ICONS} from '@/components/contents/content-type-icons';
import {DeleteDialog} from '@/components/delete-dialog';
import {CorrectTrackDialog} from '@/components/library/correct-track-dialog';
import {LanguageName} from '@/components/library/language-name';
import {MatchMediaFileDialog} from '@/components/library/match-media-file-dialog';
import {MediaFilePoster} from '@/components/library/media-file-poster';
import {useMediaTypeNames} from '@/components/sources/texts';
import {Badge} from '@/components/ui/badge';
import {Button, buttonVariants} from '@/components/ui/button';

/**
 * The Media File selected beside the Media Browser's list: what it holds, the buttons that play it,
 * match it by hand or remove it, then a video's tracks, which can be corrected, and its file.
 */
export function MediaFileDetails({
  mediaFile,
  onClose,
}: {
  mediaFile: MediaFile;
  onClose: () => void;
}) {
  const {t, i18n} = useTranslation(['web', 'core']);
  const mediaTypeNames = useMediaTypeNames();
  const [isMatching, setIsMatching] = useState(false);
  const [isRemoving, setIsRemoving] = useState(false);
  const removeMediaFile = useMutation(mediaFiles.mediaFileRemovalMutation);
  const details = mediaFiles.mediaFileDetails(mediaFile, i18n.language);
  const isVideo = mediaFile.media_type !== 'ebook';
  const MediaTypeIcon = MEDIA_TYPE_ICONS[mediaFile.media_type];

  return (
    <div className="flex flex-col gap-6 p-6">
      <div className="flex items-start justify-between gap-2">
        <h2 className="min-w-0 text-lg leading-tight font-semibold wrap-break-word">
          {details.title}
        </h2>
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label={t($ => $.web.mediaBrowser.closeDetails)}
          onClick={onClose}
          className="-mt-1 -mr-2"
        >
          <XIcon />
        </Button>
      </div>

      <div className="flex flex-col gap-4">
        <div className="flex items-start gap-4">
          <MediaFilePoster mediaFile={mediaFile} width={80} className="w-20" />
          <div className="flex min-w-0 flex-col items-start gap-2">
            {mediaFile.content ? (
              <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
                {details.partNames.map(name => (
                  <Badge key={name} variant="secondary" size="sm" className="tabular-nums">
                    {name}
                  </Badge>
                ))}
                {details.date && <span>{details.date}</span>}
              </p>
            ) : (
              <p className="text-sm text-muted-foreground">
                {t($ => $.web.mediaBrowser.notMatched)}
              </p>
            )}
            <Badge variant="muted" size="sm">
              <MediaTypeIcon />
              {mediaTypeNames[mediaFile.media_type]}
            </Badge>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          {details.canPlay && (
            <Link to="/watch/$id" params={{id: mediaFile.id}} className={buttonVariants()}>
              <PlayIcon />
              {t($ => $.core.contents.play)}
            </Link>
          )}
          <Button
            variant="secondary"
            onClick={() => {
              setIsMatching(true);
            }}
          >
            <FileSearchIcon />
            {mediaFile.content
              ? t($ => $.web.mediaBrowser.rematch)
              : t($ => $.web.mediaBrowser.match)}
          </Button>
          <Button
            variant="ghost"
            onClick={() => {
              setIsRemoving(true);
            }}
          >
            <Trash2Icon />
            {t($ => $.web.mediaBrowser.remove)}
          </Button>
        </div>
      </div>

      {isVideo && <VideoTracks details={details} format={mediaFile.format} />}
      {isVideo && <AudioTracks details={details} />}
      {isVideo && <SubtitleTracks details={details} />}

      <Section label={t($ => $.web.mediaBrowser.file)}>
        <p className="font-mono text-xs break-all text-muted-foreground">{mediaFile.path}</p>
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-4 gap-y-2 text-sm">
          <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.columns.added)}</dt>
          <dd>
            <time dateTime={mediaFile.added_at}>{details.added}</time>
          </dd>
          <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.size)}</dt>
          <dd>{details.size}</dd>
          {!isVideo && (
            <>
              <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.format)}</dt>
              <dd className="uppercase">{mediaFile.format}</dd>
            </>
          )}
        </dl>
      </Section>

      <MatchMediaFileDialog mediaFile={mediaFile} open={isMatching} onOpenChange={setIsMatching} />
      <DeleteDialog
        title={t($ => $.web.mediaBrowser.removeDialog.title)}
        confirmLabel={t($ => $.web.mediaBrowser.remove)}
        description={t($ => $.web.mediaBrowser.removeDialog.description)}
        deletedMessage={t($ => $.web.mediaBrowser.removeDialog.removed)}
        onDelete={async () => {
          await removeMediaFile.mutateAsync(mediaFile.id);
          onClose();
        }}
        open={isRemoving}
        onOpenChange={setIsRemoving}
      />
    </div>
  );
}

/** A section of the details, such as Audio, with its label. */
function Section({label, children}: {label: string; children: ReactNode}) {
  return (
    <section className="flex min-w-0 flex-col gap-2">
      <h3 className="text-xs font-semibold tracking-wider text-subtle-foreground uppercase">
        {label}
      </h3>
      {children}
    </section>
  );
}

/** The video's main Video Track: its definition, codec, container and frame rate. */
function VideoTracks({details, format}: {details: mediaFiles.MediaFileDetails; format: string}) {
  const {t} = useTranslation('web');
  return (
    <Section label={t($ => $.web.mediaBrowser.video)}>
      <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-4 gap-y-2 text-sm">
        {details.resolution && (
          <>
            <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.resolution)}</dt>
            <dd>
              <Badge variant="muted" size="sm">
                {details.resolution}
              </Badge>
            </dd>
          </>
        )}
        {details.videoCodec && (
          <>
            <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.codec)}</dt>
            <dd>
              <Badge variant="muted" size="sm">
                {details.videoCodec}
              </Badge>
            </dd>
          </>
        )}
        <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.container)}</dt>
        <dd>
          <Badge variant="muted" size="sm">
            {format}
          </Badge>
        </dd>
        {details.frameRate !== null && (
          <>
            <dt className="text-muted-foreground">{t($ => $.web.mediaBrowser.frameRate)}</dt>
            <dd>{t($ => $.web.mediaBrowser.framesPerSecond, {rate: details.frameRate})}</dd>
          </>
        )}
      </dl>
    </Section>
  );
}

/** The video's Audio Tracks: each one's language, codec and channels. */
function AudioTracks({details}: {details: mediaFiles.MediaFileDetails}) {
  const {t} = useTranslation('web');
  return (
    <Section label={t($ => $.web.mediaBrowser.audioCount, {count: details.audioTracks.length})}>
      {details.audioTracks.length === 0 ? (
        <p className="text-sm text-muted-foreground">{t($ => $.web.mediaBrowser.none)}</p>
      ) : (
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-4 gap-y-2 text-sm">
          {details.audioTracks.map(track => (
            <TrackRow
              key={track.correctable.id}
              language={track.language}
              correctable={track.correctable}
            >
              <Badge variant="muted" size="sm">
                {track.codec}
              </Badge>
              {track.channels && (
                <Badge variant="muted" size="sm">
                  {track.channels}
                </Badge>
              )}
            </TrackRow>
          ))}
        </dl>
      )}
    </Section>
  );
}

/** The video's Text Tracks, then its Subtitle Files': each one's language, and what it is. */
function SubtitleTracks({details}: {details: mediaFiles.MediaFileDetails}) {
  const {t} = useTranslation('web');
  return (
    <Section
      label={t($ => $.web.mediaBrowser.subtitlesCount, {count: details.subtitleTracks.length})}
    >
      {details.subtitleTracks.length === 0 ? (
        <p className="text-sm text-muted-foreground">{t($ => $.web.mediaBrowser.none)}</p>
      ) : (
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-4 gap-y-2 text-sm">
          {details.subtitleTracks.map(track => (
            <TrackRow
              key={track.correctable.id}
              language={track.language}
              correctable={track.correctable}
            >
              {track.isDefault && (
                <Badge variant="muted" size="sm">
                  {t($ => $.web.mediaBrowser.default)}
                </Badge>
              )}
              {track.isForced && (
                <Badge variant="muted" size="sm">
                  {t($ => $.web.mediaBrowser.forced)}
                </Badge>
              )}
              {track.isSdh && (
                <Badge variant="muted" size="sm">
                  {t($ => $.web.mediaBrowser.sdh)}
                </Badge>
              )}
            </TrackRow>
          ))}
        </dl>
      )}
    </Section>
  );
}

/**
 * A track: its language's flag and name, then what else shows of it, and the button that corrects
 * it.
 */
function TrackRow({
  language,
  correctable,
  children,
}: {
  /** Null when the file doesn't say, or for a tag without a name, such as `kr` */
  language: LanguageLabel | null;
  correctable: CorrectableTrack;
  children: ReactNode;
}) {
  const {t} = useTranslation('web');
  // A tag without a name shows as it is
  const name =
    language?.name ?? correctable.details.language ?? t($ => $.web.mediaBrowser.unknownLanguage);
  return (
    <>
      <dt className="min-w-0">
        <LanguageName name={name} flag={language?.flag} />
      </dt>
      <dd className="flex items-center gap-2">
        <span className="flex min-w-0 flex-1 flex-wrap items-center gap-1">{children}</span>
        <CorrectTrackDialog track={correctable} />
      </dd>
    </>
  );
}
