import {
  AudioTrackRadioGroup,
  CaptionsRadioGroup,
  FullscreenButton,
  type MediaVideoRendition,
  Menu,
  MuteButton,
  QualityRadioGroup,
  selectQuality,
  useAudioTrackOptions,
  useCaptionsOptions,
  usePlayer,
  useQualityOptions,
} from '@videojs/react';
import {
  formatAutoQualityLabel,
  formatQualityLabel,
  orderQualityOptions,
  type QualityLabels,
  type StreamQualityLevel,
} from '@watchclub/core/playback/qualities';
import {cn} from 'cn';
import {
  CaptionsIcon,
  CheckIcon,
  ChevronLeftIcon,
  ChevronRightIcon,
  LanguagesIcon,
  MaximizeIcon,
  MinimizeIcon,
  SettingsIcon,
  Volume2Icon,
  VolumeXIcon,
} from 'lucide-react';
import {type ReactNode, useCallback, useMemo} from 'react';
import {useTranslation} from 'react-i18next';

/** Shared style for icon buttons in the Player's controls overlay. */
export const PLAYER_ICON_BUTTON_CLASS =
  'inline-flex size-10 sm:size-12 [&_svg]:size-6 sm:[&_svg]:size-7 items-center justify-center rounded-md text-white outline-none cursor-pointer hover:bg-white/20 focus-visible:ring-2 focus-visible:ring-white/80';

const POPUP_CLASS =
  'z-50 m-0 w-max min-w-48 max-w-[min(--spacing(72),var(--media-menu-available-width))] max-h-(--media-menu-available-height) overflow-y-auto overscroll-contain rounded-control border border-white/10 bg-black/90 p-tight text-left text-sm text-white shadow-overlay backdrop-blur-sm [--media-popover-boundary-offset:--spacing(2)] [--media-popover-side-offset:--spacing(2)]';

const MENU_ITEM_CLASS =
  'flex min-h-touch-target w-full cursor-pointer items-center gap-related rounded-control px-related text-left outline-none data-highlighted:bg-white/20 data-[availability=unavailable]:hidden [&>svg]:size-icon-sm [&>svg]:shrink-0 [&>svg]:text-white/60';

const RADIO_ITEM_CLASS =
  'flex min-h-touch-target w-full cursor-pointer items-center gap-related rounded-control px-related text-left outline-none data-highlighted:bg-white/20';

const MENU_TITLE_CLASS =
  'px-related py-tight text-xs font-semibold uppercase tracking-wider text-white/60';

interface QualityMenuModel {
  formatRendition: (rendition: MediaVideoRendition) => string;
  levelsById: ReadonlyMap<string, StreamQualityLevel>;
  /** Label shown for Auto while Auto is selected, including the active height when known */
  autoActiveLabel: string;
  /** Label shown for Auto while a manual Quality is selected */
  autoIdleLabel: string;
}

/**
 * The right-hand controls of the Player's top bar: Quality, Audio, and Subtitles menus on wide
 * screens (each hidden when unavailable), Mute on pointer devices, Fullscreen, and a Settings
 * menu folding Quality, Audio, and Subtitles into submenus on narrow screens.
 */
export function PlayerTopBarActions({
  renditionUrlsById,
}: {
  renditionUrlsById: ReadonlyMap<string, string>;
}) {
  const {t} = useTranslation('web');
  const qualityMenu = useQualityMenuModel(renditionUrlsById);
  const subtitlesOffLabel = t($ => $.web.player.subtitlesOff);

  return (
    <div className="flex shrink-0 items-center gap-tight">
      <StandaloneQualityMenu label={t($ => $.web.player.quality)} qualityMenu={qualityMenu} />

      <StandaloneAudioMenu label={t($ => $.web.player.audio)} />

      <StandaloneSubtitlesMenu
        label={t($ => $.web.player.subtitles)}
        offLabel={subtitlesOffLabel}
      />

      {/* Phones use their hardware volume buttons */}
      <MuteButton className={cn('group/mute pointer-coarse:hidden', PLAYER_ICON_BUTTON_CLASS)}>
        <Volume2Icon className="group-data-muted/mute:hidden" />
        <VolumeXIcon className="hidden group-data-muted/mute:block" />
      </MuteButton>

      <FullscreenButton className={cn('group/fullscreen', PLAYER_ICON_BUTTON_CLASS)}>
        <MaximizeIcon className="group-data-fullscreen/fullscreen:hidden" />
        <MinimizeIcon className="hidden group-data-fullscreen/fullscreen:block" />
      </FullscreenButton>

      <SettingsMenu qualityMenu={qualityMenu} subtitlesOffLabel={subtitlesOffLabel} />
    </div>
  );
}

/** Builds the labels and level metadata needed to format and sort the Quality menu. */
function useQualityMenuModel(renditionUrlsById: ReadonlyMap<string, string>): QualityMenuModel {
  const {t} = useTranslation('web');
  const qualityState = usePlayer(selectQuality);
  const videoRenditionList = qualityState?.videoRenditionList;
  const activeHeight = qualityState?.activeVideoRendition?.height;

  const qualityLabels = useMemo<QualityLabels>(
    () => ({
      auto: t($ => $.web.player.auto),
      autoWithHeight: height => t($ => $.web.player.autoWithHeight, {height}),
      original: t($ => $.web.player.original),
      originalWithHeight: height => t($ => $.web.player.originalWithHeight, {height}),
    }),
    [t],
  );

  const formatRendition = useCallback(
    (rendition: MediaVideoRendition) =>
      formatQualityLabel(
        {url: renditionUrlsById.get(rendition.id), height: rendition.height},
        qualityLabels,
      ),
    [renditionUrlsById, qualityLabels],
  );

  const levelsById = useMemo(() => {
    const map = new Map<string, StreamQualityLevel>();
    for (const rendition of videoRenditionList ?? []) {
      map.set(rendition.id, {
        url: renditionUrlsById.get(rendition.id),
        height: rendition.height,
        bitrate: rendition.bitrate,
      });
    }
    return map;
  }, [videoRenditionList, renditionUrlsById]);

  const autoActiveLabel = formatAutoQualityLabel(qualityLabels, activeHeight);

  return {formatRendition, levelsById, autoActiveLabel, autoIdleLabel: qualityLabels.auto};
}

/** Standalone top-bar Quality menu, shown on wide screens when more than one Quality exists. */
function StandaloneQualityMenu({
  label,
  qualityMenu,
}: {
  label: string;
  qualityMenu: QualityMenuModel;
}) {
  return (
    <Menu.Root side="bottom" align="end" boundary="container">
      <QualityRadioGroup.Root label={label} formatRendition={qualityMenu.formatRendition}>
        <Menu.Trigger
          className={cn(PLAYER_ICON_BUTTON_CLASS, '@max-xl/player:hidden')}
          aria-label={label}
          title={label}
        >
          <SettingsIcon />
        </Menu.Trigger>

        <Menu.Popup className={POPUP_CLASS}>
          <Menu.Content className="block outline-none">
            <p className={MENU_TITLE_CLASS}>{label}</p>
            <QualityOptions label={label} qualityMenu={qualityMenu} />
          </Menu.Content>
        </Menu.Popup>
      </QualityRadioGroup.Root>
    </Menu.Root>
  );
}

/** Standalone top-bar Audio menu, shown on wide screens when more than one Audio Track exists. */
function StandaloneAudioMenu({label}: {label: string}) {
  return (
    <Menu.Root side="bottom" align="end" boundary="container">
      <AudioTrackRadioGroup.Root label={label}>
        <Menu.Trigger
          className={cn(PLAYER_ICON_BUTTON_CLASS, '@max-xl/player:hidden')}
          aria-label={label}
          title={label}
        >
          <LanguagesIcon />
        </Menu.Trigger>

        <Menu.Popup className={POPUP_CLASS}>
          <Menu.Content className="block outline-none">
            <p className={MENU_TITLE_CLASS}>{label}</p>
            <AudioOptions />
          </Menu.Content>
        </Menu.Popup>
      </AudioTrackRadioGroup.Root>
    </Menu.Root>
  );
}

/** Standalone top-bar Subtitles menu, shown on wide screens when Text Tracks exist. */
function StandaloneSubtitlesMenu({label, offLabel}: {label: string; offLabel: string}) {
  return (
    <Menu.Root side="bottom" align="end" boundary="container">
      <CaptionsRadioGroup.Root label={label}>
        <Menu.Trigger
          className={cn(PLAYER_ICON_BUTTON_CLASS, '@max-xl/player:hidden')}
          aria-label={label}
          title={label}
        >
          <CaptionsIcon />
        </Menu.Trigger>

        <Menu.Popup className={POPUP_CLASS}>
          <Menu.Content className="block outline-none">
            <p className={MENU_TITLE_CLASS}>{label}</p>
            <SubtitlesOptions offLabel={offLabel} />
          </Menu.Content>
        </Menu.Popup>
      </CaptionsRadioGroup.Root>
    </Menu.Root>
  );
}

/**
 * Narrow-screen Settings menu folding Quality, Audio, and Subtitles into submenus. Hidden when
 * none of the three has options to pick from.
 */
function SettingsMenu({
  qualityMenu,
  subtitlesOffLabel,
}: {
  qualityMenu: QualityMenuModel;
  subtitlesOffLabel: string;
}) {
  const {t} = useTranslation('web');
  const qualityOptions = useQualityOptions({formatRendition: qualityMenu.formatRendition});
  const audioOptions = useAudioTrackOptions();
  const captionsOptions = useCaptionsOptions();

  const hasAnyOption =
    !(qualityOptions?.hidden ?? true) ||
    !(audioOptions?.hidden ?? true) ||
    !(captionsOptions?.hidden ?? true);

  if (!hasAnyOption) {
    return null;
  }

  const settingsLabel = t($ => $.web.player.settings);
  const qualityLabel = t($ => $.web.player.quality);
  const audioLabel = t($ => $.web.player.audio);
  const subtitlesLabel = t($ => $.web.player.subtitles);

  const qualityHint =
    qualityOptions?.value === 'auto'
      ? qualityMenu.autoActiveLabel
      : (qualityOptions?.selectedLabel ?? '');
  const subtitlesHint =
    captionsOptions?.value === 'off' ? subtitlesOffLabel : (captionsOptions?.selectedLabel ?? '');

  return (
    <Menu.Root side="bottom" align="end" boundary="container">
      <Menu.Trigger
        className={cn(PLAYER_ICON_BUTTON_CLASS, '@xl/player:hidden')}
        aria-label={settingsLabel}
        title={settingsLabel}
      >
        <SettingsIcon />
      </Menu.Trigger>

      {/* keepMounted keeps the nested radio groups live so unavailable submenus stay hidden */}
      <Menu.Popup keepMounted className={POPUP_CLASS}>
        <Menu.Content className="block outline-none data-child-open:hidden">
          <p className={MENU_TITLE_CLASS}>{settingsLabel}</p>

          <Menu.Root>
            <QualityRadioGroup.Root
              label={qualityLabel}
              formatRendition={qualityMenu.formatRendition}
            >
              <SubmenuTriggerItem icon={<SettingsIcon />} label={qualityLabel} hint={qualityHint} />
              <SubmenuContent label={qualityLabel}>
                <QualityOptions label={qualityLabel} qualityMenu={qualityMenu} />
              </SubmenuContent>
            </QualityRadioGroup.Root>
          </Menu.Root>

          <Menu.Root>
            <AudioTrackRadioGroup.Root label={audioLabel}>
              <SubmenuTriggerItem
                icon={<LanguagesIcon />}
                label={audioLabel}
                hint={audioOptions?.selectedLabel ?? ''}
              />
              <SubmenuContent label={audioLabel}>
                <AudioOptions />
              </SubmenuContent>
            </AudioTrackRadioGroup.Root>
          </Menu.Root>

          <Menu.Root>
            <CaptionsRadioGroup.Root label={subtitlesLabel}>
              <SubmenuTriggerItem
                icon={<CaptionsIcon />}
                label={subtitlesLabel}
                hint={subtitlesHint}
              />
              <SubmenuContent label={subtitlesLabel}>
                <SubtitlesOptions offLabel={subtitlesOffLabel} />
              </SubmenuContent>
            </CaptionsRadioGroup.Root>
          </Menu.Root>
        </Menu.Content>
      </Menu.Popup>
    </Menu.Root>
  );
}

/** A Settings menu row that opens a submenu and previews the active choice on the right. */
function SubmenuTriggerItem({icon, label, hint}: {icon: ReactNode; label: string; hint: string}) {
  return (
    <Menu.Trigger className={MENU_ITEM_CLASS}>
      {icon}
      <span className="flex-1 whitespace-nowrap">{label}</span>
      <span className="min-w-0 truncate text-white/60">{hint}</span>
      <ChevronRightIcon />
    </Menu.Trigger>
  );
}

/** Submenu page portaled into the Settings popup, starting with a back item to return. */
function SubmenuContent({label, children}: {label: string; children: ReactNode}) {
  return (
    <Menu.Content className="block outline-none">
      <Menu.Item className={MENU_ITEM_CLASS}>
        <ChevronLeftIcon />
        <span className="flex-1 whitespace-nowrap font-semibold">{label}</span>
      </Menu.Item>
      {children}
    </Menu.Content>
  );
}

/**
 * Renders the Quality radio options with Auto first, followed by highest height to lowest.
 * Uses bare `Auto` while a manual Quality is picked, and `Auto (720p)` only while Auto is active.
 */
function QualityOptions({label, qualityMenu}: {label: string; qualityMenu: QualityMenuModel}) {
  const quality = useQualityOptions({label, formatRendition: qualityMenu.formatRendition});
  if (quality === null) {
    return null;
  }

  const orderedOptions = orderQualityOptions(quality.options, qualityMenu.levelsById);
  const autoLabel =
    quality.value === 'auto' ? qualityMenu.autoActiveLabel : qualityMenu.autoIdleLabel;

  return (
    <Menu.RadioGroup
      value={quality.value}
      onValueChange={quality.setValue}
      aria-label={quality.label}
      aria-disabled={quality.disabled || undefined}
      hidden={quality.hidden}
    >
      {orderedOptions.map(option => (
        <PlayerRadioItem
          key={option.value}
          value={option.value}
          disabled={option.disabled}
          data-rendition={option.value}
        >
          {option.value === 'auto' ? autoLabel : option.label}
        </PlayerRadioItem>
      ))}
    </Menu.RadioGroup>
  );
}

function AudioOptions() {
  return (
    <AudioTrackRadioGroup.Options
      renderItem={(props, item) => <PlayerRadioItem {...props}>{item.label}</PlayerRadioItem>}
    />
  );
}

function SubtitlesOptions({offLabel}: {offLabel: string}) {
  return (
    <CaptionsRadioGroup.Options
      renderItem={(props, item) => (
        <PlayerRadioItem {...props}>{item.value === 'off' ? offLabel : item.label}</PlayerRadioItem>
      )}
    />
  );
}

/** One selectable radio option inside a Player menu, with a leading checkmark when checked. */
function PlayerRadioItem({
  children,
  ...props
}: Omit<Menu.RadioItemProps, 'children'> & {children: ReactNode}) {
  return (
    <Menu.RadioItem {...props} className={RADIO_ITEM_CLASS}>
      <Menu.ItemIndicator forceMount className="opacity-0 in-aria-checked:opacity-100">
        <CheckIcon className="size-icon-sm" />
      </Menu.ItemIndicator>
      <span className="whitespace-nowrap">{children}</span>
    </Menu.RadioItem>
  );
}
