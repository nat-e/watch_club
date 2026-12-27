import * as videojs from '@videojs/react';
import type {AudioTrackChoice} from '@watchclub/api';
import {isForcedSubtitles} from '@watchclub/core/playback/forced-subtitles';
import {
  type QualityLabels,
  type QualityLevel,
  qualityMenu,
} from '@watchclub/core/playback/qualities';
import type {ShownChoices} from '@watchclub/core/problem-reports/problem-reports';
import {cn} from 'cn';
import * as icons from 'lucide-react';
import type {ReactNode} from 'react';
import {createPortal} from 'react-dom';
import {useTranslation} from 'react-i18next';

/** Shared style for icon buttons in the Player's controls overlay. */
export const PLAYER_ICON_BUTTON_CLASS =
  'inline-flex size-10 sm:size-12 [&_svg]:size-6 sm:[&_svg]:size-7 items-center justify-center rounded-md text-white outline-none cursor-pointer hover:bg-white/20 focus-visible:ring-2 focus-visible:ring-white/80 disabled:cursor-default disabled:opacity-40 disabled:hover:bg-transparent';

const POPUP_CLASS =
  'z-50 m-0 w-max min-w-48 max-w-[min(--spacing(72),var(--media-menu-available-width))] max-h-(--media-menu-available-height) overflow-y-auto overscroll-contain rounded-control border border-white/10 bg-black/90 p-tight text-left text-sm text-white shadow-overlay backdrop-blur-sm [--media-popover-boundary-offset:--spacing(2)] [--media-popover-side-offset:--spacing(2)]';

const MENU_ITEM_CLASS =
  'flex min-h-touch-target w-full cursor-pointer items-center gap-related rounded-control px-related text-left outline-none data-highlighted:bg-white/20 aria-disabled:cursor-default aria-disabled:opacity-40 aria-disabled:data-highlighted:bg-transparent [&>svg]:size-icon-sm [&>svg]:shrink-0 [&>svg]:text-white/60';

const RADIO_ITEM_CLASS =
  'flex min-h-touch-target w-full cursor-pointer items-center gap-related rounded-control px-related text-left outline-none data-highlighted:bg-white/20';

const MENU_TITLE_CLASS =
  'px-related py-tight text-xs font-semibold uppercase tracking-wider text-white/60';

/** One selectable option inside a Player menu. */
interface PlayerMenuOption {
  value: string;
  label: string;
  disabled?: boolean;
}

/** One Player menu (Quality, Audio, or Subtitles) with its current selection and choices. */
interface PlayerMenu {
  key: 'quality' | 'audio' | 'subtitles';
  label: string;
  icon: ReactNode;
  value: string;
  selectedLabel: string;
  disabled: boolean;
  options: PlayerMenuOption[];
  onSelect?: (value: string) => void;
}

/**
 * The right-hand controls of the Player's top bar: Quality (when more than one exists), Audio and
 * Subtitles menus and Report a problem on wide screens (a track menu without tracks is greyed out),
 * Mute on pointer devices, casting where the browser can, Fullscreen, and a Settings menu folding
 * those menus into submenus, with Report a problem, on narrow screens.
 */
export function PlayerTopBarActions({
  audioTracks,
  renditionUrlsById,
  onCast,
  onReportProblem,
}: {
  /** Those of the video, with their forced subtitles, which the menu leaves out */
  audioTracks: readonly AudioTrackChoice[];
  renditionUrlsById: ReadonlyMap<string, string>;
  /** Casts to a TV, or null where this browser can't */
  onCast: (() => void) | null;
  /** Reports a problem, with what the menus show now */
  onReportProblem: (shown: ShownChoices) => void;
}) {
  const {t} = useTranslation('core');
  const {menus, shown} = usePlayerMenus(audioTracks, renditionUrlsById);
  const reportProblem = () => {
    onReportProblem(shown);
  };

  return (
    <div className="flex shrink-0 items-center gap-tight">
      {menus.map(menu => (
        <StandaloneMenu key={menu.key} menu={menu} />
      ))}

      <button
        type="button"
        onClick={reportProblem}
        aria-label={t($ => $.core.reportProblem.title)}
        title={t($ => $.core.reportProblem.title)}
        className={cn(PLAYER_ICON_BUTTON_CLASS, '@max-xl/player:hidden')}
      >
        <icons.FlagIcon />
      </button>

      {/* Phones use their hardware volume buttons */}
      <videojs.MuteButton
        className={cn('group/mute pointer-coarse:hidden', PLAYER_ICON_BUTTON_CLASS)}
      >
        <icons.Volume2Icon className="group-data-muted/mute:hidden" />
        <icons.VolumeXIcon className="hidden group-data-muted/mute:block" />
      </videojs.MuteButton>

      {onCast && (
        <button
          type="button"
          onClick={onCast}
          aria-label={t($ => $.core.casting.castToTv)}
          title={t($ => $.core.casting.castToTv)}
          className={PLAYER_ICON_BUTTON_CLASS}
        >
          <icons.CastIcon />
        </button>
      )}

      <videojs.FullscreenButton className={cn('group/fullscreen', PLAYER_ICON_BUTTON_CLASS)}>
        <icons.MaximizeIcon className="group-data-fullscreen/fullscreen:hidden" />
        <icons.MinimizeIcon className="hidden group-data-fullscreen/fullscreen:block" />
      </videojs.FullscreenButton>

      <SettingsMenu menus={menus} onReportProblem={reportProblem} />
    </div>
  );
}

/**
 * Returns the Player menus (Quality when more than one exists, plus Audio and Subtitles always,
 * disabled when empty), applying WatchClub's Quality ordering/labels and localized Subtitles "Off"
 * label. Forced subtitles show as Off. `shown` has the names of what plays, the only Quality and forced
 * subtitles included.
 */
function usePlayerMenus(
  audioTracks: readonly AudioTrackChoice[],
  renditionUrlsById: ReadonlyMap<string, string>,
): {
  menus: PlayerMenu[];
  shown: ShownChoices;
} {
  const {t} = useTranslation('core');
  const quality = videojs.useQualityOptions();
  const qualityState = videojs.usePlayer(videojs.selectQuality);
  const audio = videojs.useAudioTrackOptions();
  const subtitles = videojs.useCaptionsOptions();

  const menus: PlayerMenu[] = [];
  let shownQuality: string | null = null;

  if (quality !== null) {
    const qualityLabels: QualityLabels = {
      auto: t($ => $.core.player.auto),
      autoWithHeight: height => t($ => $.core.player.autoWithHeight, {height}),
      original: t($ => $.core.player.original),
      originalWithHeight: height => t($ => $.core.player.originalWithHeight, {height}),
    };
    const levels: QualityLevel[] = Array.from(
      qualityState?.videoRenditionList ?? [],
      rendition => ({
        id: rendition.id,
        url: renditionUrlsById.get(rendition.id),
        height: rendition.height,
        bitrate: rendition.bitrate,
      }),
    );
    const builtQualityMenu = qualityMenu(levels, {
      selectedId: quality.value === 'auto' ? null : quality.value,
      activeHeight: qualityState?.activeVideoRendition?.height,
      labels: qualityLabels,
    });
    shownQuality = builtQualityMenu.selectedLabel || null;

    // Video.js hides it when there's nothing to choose, as with only one Quality
    if (!quality.hidden) {
      menus.push({
        key: 'quality',
        label: t($ => $.core.player.quality),
        icon: <icons.SettingsIcon />,
        value: quality.value,
        selectedLabel: builtQualityMenu.selectedLabel,
        disabled: quality.disabled,
        options: builtQualityMenu.options.map(option => ({
          value: option.id ?? 'auto',
          label: option.label,
        })),
        onSelect: quality.setValue,
      });
    }
  }

  // Video.js hides Audio when only one track exists; keep it openable so the User still sees its language
  const audioOptions = audio?.options ?? [];
  const audioLabel = audio?.selectedLabel ?? '';
  menus.push({
    key: 'audio',
    label: t($ => $.core.player.audio),
    icon: <icons.LanguagesIcon />,
    value: audio?.value ?? '',
    selectedLabel: audioLabel,
    disabled: audio === null || audioOptions.length === 0,
    options: audioOptions.map(option => ({
      value: option.value,
      label: option.label,
      disabled: option.disabled,
    })),
    onSelect: audio?.setValue,
  });

  // Video.js always prepends "off", so a single option means there are no subtitles to pick
  const isForced = ({label}: {label: string}) => isForcedSubtitles(audioTracks, label);
  const allSubtitles = subtitles?.options ?? [];
  const subtitleOptions = allSubtitles.filter(option => !isForced(option));
  const hasSubtitles = subtitleOptions.length > 1;
  const subtitlesOffLabel = t($ => $.core.player.subtitlesOff);
  const pickedSubtitles = subtitleOptions.find(option => option.value === subtitles?.value);
  const shownForced = allSubtitles.find(
    option => option.value === subtitles?.value && isForced(option),
  );
  const isOff = pickedSubtitles === undefined || pickedSubtitles.value === 'off';
  const subtitlesLabel = !hasSubtitles ? '' : isOff ? subtitlesOffLabel : pickedSubtitles.label;
  menus.push({
    key: 'subtitles',
    label: t($ => $.core.player.subtitles),
    icon: <icons.CaptionsIcon />,
    value: pickedSubtitles?.value ?? 'off',
    selectedLabel: subtitlesLabel,
    disabled: subtitles === null || !hasSubtitles,
    options: subtitleOptions.map(option => ({
      value: option.value,
      label: option.value === 'off' ? subtitlesOffLabel : option.label,
      disabled: option.disabled,
    })),
    onSelect: subtitles?.setValue,
  });

  return {
    menus,
    // A menu that shows nothing yet has a blank label
    shown: {
      audio: audioLabel || null,
      subtitles: shownForced?.label ?? (subtitlesLabel || null),
      quality: shownQuality,
    },
  };
}

/**
 * A menu that a button of the top bar opens, from its `Menu.Trigger` and its `TopBarMenuPopup`. A
 * click outside only closes it: Video.js would let it act on what's under it too, such as pause the
 * video.
 */
function TopBarMenu({children}: {children: ReactNode}) {
  return (
    <videojs.Menu.Root side="bottom" align="end" boundary="container" closeOnOutsideClick={false}>
      {children}
      <MenuBackdrop />
    </videojs.Menu.Root>
  );
}

/**
 * The layer between the Player and its open menu, which takes the clicks outside the menu. The focus
 * then goes to the Player rather than to the menu's button, which Space would press.
 */
function MenuBackdrop() {
  const {menu, state} = videojs.useMenuContext();
  const container = videojs.useContainer();

  if (!state.open || container === null) {
    return null;
  }
  return createPortal(
    // Over the controls and the prompts, and under the menu, which is in the browser's top layer
    // biome-ignore lint/a11y/noStaticElementInteractions: Escape closes the menu from the keyboard
    <div
      role="presentation"
      // Keeps the click from the Player's gestures, as for its other controls
      data-interactive=""
      className="absolute inset-0 z-50"
      // Keeps the focus in the menu: losing it would close the menu before the click, which would
      // then reach what's under
      onMouseDown={event => {
        event.preventDefault();
      }}
      onClick={() => {
        menu.close('outside-click');
        container.focus({preventScroll: true});
      }}
    />,
    container,
  );
}

/** The panel of a top-bar menu, which stays open when the User clicks its scrollbar or its padding. */
function TopBarMenuPopup({children}: {children: ReactNode}) {
  return (
    <videojs.Menu.Popup
      className={POPUP_CLASS}
      // Keeps the focus on the menu's item, for the keyboard: the click would move it to the Player,
      // which closes the menu
      onMouseDown={event => {
        event.preventDefault();
      }}
    >
      {children}
    </videojs.Menu.Popup>
  );
}

/** One standalone top-bar menu on wide screens (Quality, Audio, or Subtitles). */
function StandaloneMenu({menu}: {menu: PlayerMenu}) {
  return (
    <TopBarMenu>
      <videojs.Menu.Trigger
        disabled={menu.disabled}
        className={cn(PLAYER_ICON_BUTTON_CLASS, '@max-xl/player:hidden')}
        aria-label={menu.label}
        title={menu.label}
      >
        {menu.icon}
      </videojs.Menu.Trigger>

      <TopBarMenuPopup>
        <videojs.Menu.Content className="block outline-none">
          <p className={MENU_TITLE_CLASS}>{menu.label}</p>
          <MenuRadioOptions menu={menu} />
        </videojs.Menu.Content>
      </TopBarMenuPopup>
    </TopBarMenu>
  );
}

/** Narrow-screen Settings menu folding the Player menus into submenus, with Report a problem. */
function SettingsMenu({
  menus,
  onReportProblem,
}: {
  menus: readonly PlayerMenu[];
  onReportProblem: () => void;
}) {
  const {t} = useTranslation('core');
  const settingsLabel = t($ => $.core.player.settings);

  return (
    <TopBarMenu>
      <videojs.Menu.Trigger
        className={cn(PLAYER_ICON_BUTTON_CLASS, '@xl/player:hidden')}
        aria-label={settingsLabel}
        title={settingsLabel}
      >
        <icons.SettingsIcon />
      </videojs.Menu.Trigger>

      <TopBarMenuPopup>
        <videojs.Menu.Content className="block outline-none data-child-open:hidden">
          <p className={MENU_TITLE_CLASS}>{settingsLabel}</p>

          {menus.map(menu => (
            // Closes with the whole menu
            <videojs.Menu.Root key={menu.key} closeOnOutsideClick={false}>
              <videojs.Menu.Trigger disabled={menu.disabled} className={MENU_ITEM_CLASS}>
                {menu.icon}
                <span className="flex-1 whitespace-nowrap">{menu.label}</span>
                <span className="min-w-0 truncate text-white/60">{menu.selectedLabel}</span>
                {!menu.disabled && <icons.ChevronRightIcon />}
              </videojs.Menu.Trigger>

              <videojs.Menu.Content className="block outline-none">
                <videojs.Menu.Item className={MENU_ITEM_CLASS}>
                  <icons.ChevronLeftIcon />
                  <span className="flex-1 whitespace-nowrap font-semibold">{menu.label}</span>
                </videojs.Menu.Item>
                <MenuRadioOptions menu={menu} />
              </videojs.Menu.Content>
            </videojs.Menu.Root>
          ))}

          <videojs.Menu.Item onSelect={onReportProblem} className={MENU_ITEM_CLASS}>
            <icons.FlagIcon />
            <span className="flex-1 whitespace-nowrap">{t($ => $.core.reportProblem.title)}</span>
          </videojs.Menu.Item>
        </videojs.Menu.Content>
      </TopBarMenuPopup>
    </TopBarMenu>
  );
}

/** The selectable radio options of one Player menu, with a leading checkmark on the active choice. */
function MenuRadioOptions({menu}: {menu: PlayerMenu}) {
  return (
    <videojs.Menu.RadioGroup
      value={menu.value}
      onValueChange={value => {
        menu.onSelect?.(value);
      }}
      aria-label={menu.label}
      aria-disabled={menu.disabled || undefined}
    >
      {menu.options.map(option => (
        <videojs.Menu.RadioItem
          key={option.value}
          value={option.value}
          disabled={option.disabled}
          className={RADIO_ITEM_CLASS}
        >
          <videojs.Menu.ItemIndicator forceMount className="opacity-0 in-aria-checked:opacity-100">
            <icons.CheckIcon className="size-icon-sm" />
          </videojs.Menu.ItemIndicator>
          <span className="whitespace-nowrap">{option.label}</span>
        </videojs.Menu.RadioItem>
      ))}
    </videojs.Menu.RadioGroup>
  );
}
