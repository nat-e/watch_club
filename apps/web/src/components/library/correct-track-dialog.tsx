import {useMutation, useQueryClient} from '@tanstack/react-query';
import {hasCode} from '@watchclub/api';
import {languageLabel} from '@watchclub/core/l10n';
import {
  languagesToPick,
  matchesLanguageSearch,
  type PickableLanguage,
} from '@watchclub/core/languages';
import {reloadMediaBrowser} from '@watchclub/core/library/media-files';
import {
  type CorrectableDetails,
  type CorrectableTrack,
  haveSameDetails,
  trackCorrectionMutation,
} from '@watchclub/core/library/track-corrections';
import {PencilIcon, SearchIcon} from 'lucide-react';
import {type Ref, useId, useMemo, useRef, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {useAppForm} from '@/components/forms/form';
import {LanguageName} from '@/components/library/language-name';
import {Button} from '@/components/ui/button';
import {Checkbox} from '@/components/ui/checkbox';
import {
  Combobox,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
  ComboboxTrigger,
} from '@/components/ui/combobox';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@/components/ui/dialog';
import {Field, FieldLabel} from '@/components/ui/field';
import {InputGroupAddon} from '@/components/ui/input-group';

/**
 * The button of a track in the Media Browser, and the dialog it opens, where the Instance
 * Administrator says what the track really is.
 */
export function CorrectTrackDialog({track}: {track: CorrectableTrack}) {
  const {t} = useTranslation('web');
  const languageNameInText = useLanguageNameInText();
  const queryClient = useQueryClient();
  const [isOpen, setIsOpen] = useState(false);
  const [hasFileChanged, setHasFileChanged] = useState(false);
  // Tells the button from the other tracks'
  const languageName = languageNameInText(track.details.language);

  return (
    <Dialog
      open={isOpen}
      onOpenChange={open => {
        setIsOpen(open);
        // Not before the dialog closes, as the track goes from the list, and the dialog with it
        if (!open && hasFileChanged) {
          setHasFileChanged(false);
          void reloadMediaBrowser(queryClient);
        }
      }}
    >
      <DialogTrigger
        render={
          <Button
            variant="ghost"
            size="icon-xs"
            className="text-subtle-foreground"
            aria-label={
              track.kind === 'audio'
                ? t($ => $.web.mediaBrowser.correctTrack.correctAudio, {language: languageName})
                : t($ => $.web.mediaBrowser.correctTrack.correctSubtitles, {
                    language: languageName,
                  })
            }
          />
        }
      >
        <PencilIcon />
      </DialogTrigger>
      <DialogContent>
        {/* In the dialog's content, so that each opening starts with what is saved */}
        <CorrectTrackForm
          track={track}
          onFileChanged={() => {
            setHasFileChanged(true);
          }}
          onSaved={() => {
            setIsOpen(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/**
 * The track's details to correct, under those detected in its file. Use detected puts the detected
 * ones back in the fields. Nothing changes before Save.
 */
function CorrectTrackForm({
  track,
  onFileChanged,
  onSaved,
}: {
  track: CorrectableTrack;
  /** Learns that the track is gone, as an import read its file again */
  onFileChanged: () => void;
  onSaved: () => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  const detectedText = useDetectedText();
  const correctTrack = useMutation(trackCorrectionMutation);
  const languageFieldRef = useRef<HTMLButtonElement>(null);
  const form = useAppForm({
    defaultValues: track.details,
    onSubmit: async ({value, createValidationError}) => {
      try {
        await correctTrack.mutateAsync({track, details: value});
      } catch (error) {
        if (hasCode(error, 'not_found')) {
          onFileChanged();
          return createValidationError(t($ => $.web.mediaBrowser.correctTrack.fileChanged));
        }
        return createValidationError(t($ => $.web.mediaBrowser.correctTrack.failed));
      }
      onSaved();
      return null;
    },
  });

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        <DialogHeader>
          <DialogTitle>
            {track.kind === 'audio'
              ? t($ => $.web.mediaBrowser.correctTrack.audioTitle)
              : t($ => $.web.mediaBrowser.correctTrack.subtitlesTitle)}
          </DialogTitle>
          <div className="flex flex-wrap gap-x-3 gap-y-1">
            <DialogDescription>
              {t($ => $.web.mediaBrowser.correctTrack.detected, {
                details: detectedText(track.detected),
              })}
            </DialogDescription>
            <form.Subscribe selector={state => haveSameDetails(state.values, track.detected)}>
              {isDetected =>
                !isDetected && (
                  <button
                    type="button"
                    className="relative cursor-pointer rounded-sm font-medium underline underline-offset-3 after:absolute after:-inset-2 hover:text-highlight-hover"
                    onClick={() => {
                      form.setFieldValue('language', track.detected.language);
                      form.setFieldValue('isForced', track.detected.isForced);
                      form.setFieldValue('isSdh', track.detected.isSdh);
                      // This button goes away
                      languageFieldRef.current?.focus();
                    }}
                  >
                    {t($ => $.web.mediaBrowser.correctTrack.useDetected)}
                  </button>
                )
              }
            </form.Subscribe>
          </div>
        </DialogHeader>
        <form.Field name="language">
          {field => (
            <LanguageField
              language={field.value}
              onChange={field.handleChange}
              triggerRef={languageFieldRef}
            />
          )}
        </form.Field>
        {track.kind === 'text' && (
          <div className="flex flex-col gap-3">
            <form.Field name="isForced">
              {field => (
                <CheckboxRow
                  label={t($ => $.web.mediaBrowser.forced)}
                  isChecked={field.value}
                  onChange={field.handleChange}
                />
              )}
            </form.Field>
            <form.Field name="isSdh">
              {field => (
                <CheckboxRow
                  label={t($ => $.web.mediaBrowser.sdh)}
                  isChecked={field.value}
                  onChange={field.handleChange}
                />
              )}
            </form.Field>
          </div>
        )}
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton requiresChange>
            {t($ => $.web.mediaBrowser.correctTrack.save)}
          </form.SubmitButton>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}

/** Returns the function that says what was detected in a file, such as "Danish · SDH". */
function useDetectedText(): (detected: CorrectableDetails) => string {
  const {t} = useTranslation('web');
  const languageNameInText = useLanguageNameInText();
  return ({language, isForced, isSdh}) =>
    [
      languageNameInText(language),
      isForced && t($ => $.web.mediaBrowser.forced),
      isSdh && t($ => $.web.mediaBrowser.sdh),
    ]
      .filter(text => text !== false)
      .join(' · ');
}

/**
 * Returns the function that names a track's language within a text, such as "français (Canada)", or
 * says that it's unknown: "kr (unknown language)" for a tag without a name, and "unknown language"
 * for null.
 */
function useLanguageNameInText(): (tag: string | null) => string {
  const {t, i18n} = useTranslation('web');
  return tag =>
    tag === null
      ? t($ => $.web.mediaBrowser.correctTrack.unknownLanguage)
      : (languageLabel(tag, i18n.language)?.nameInText ??
        t($ => $.web.mediaBrowser.correctTrack.unknownCode, {code: tag}));
}

/** The track's language, to pick in a list with a search. */
function LanguageField({
  language,
  onChange,
  triggerRef,
}: {
  /** Null when it's unknown */
  language: string | null;
  onChange: (tag: string) => void;
  triggerRef: Ref<HTMLButtonElement>;
}) {
  const {t, i18n} = useTranslation(['web', 'core']);
  const id = useId();
  const languages = useMemo(() => languagesToPick(i18n.language), [i18n.language]);
  const languageNameInText = useLanguageNameInText();
  // Not from the list, which can lack the file's language, such as `fr-BE`, or `kr` by mistake
  const label = language === null ? null : languageLabel(language, i18n.language);
  const nameWithoutLabel =
    language === null ? t($ => $.web.mediaBrowser.unknownLanguage) : languageNameInText(language);

  return (
    <Field>
      <FieldLabel htmlFor={id}>{t($ => $.web.mediaBrowser.correctTrack.language)}</FieldLabel>
      <Combobox
        items={languages}
        value={languages.find(({tag}) => tag === language) ?? null}
        onValueChange={(picked: PickableLanguage | null) => {
          if (picked) {
            onChange(picked.tag);
          }
        }}
        itemToStringLabel={(each: PickableLanguage) => each.name}
        filter={(each: PickableLanguage, search: string) => matchesLanguageSearch(each, search)}
        autoHighlight
      >
        <ComboboxTrigger
          id={id}
          ref={triggerRef}
          // As the app's SelectTrigger
          className="flex h-control-md items-center justify-between gap-related rounded-control border border-input bg-background px-group text-left text-sm transition-colors outline-none hover:bg-accent focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-focus-ring"
        >
          <LanguageName name={label?.name ?? nameWithoutLabel} flag={label?.flag} />
        </ComboboxTrigger>
        <ComboboxContent className="min-w-(--anchor-width)">
          <ComboboxInput
            showTrigger={false}
            placeholder={t($ => $.core.search.search)}
            aria-label={t($ => $.web.mediaBrowser.correctTrack.searchLanguages)}
          >
            <InputGroupAddon>
              <SearchIcon />
            </InputGroupAddon>
          </ComboboxInput>
          <ComboboxEmpty>{t($ => $.web.mediaBrowser.correctTrack.noLanguageMatches)}</ComboboxEmpty>
          <ComboboxList>
            {(each: PickableLanguage) => (
              <ComboboxItem key={each.tag} value={each}>
                <LanguageName name={each.name} flag={each.flag} />
              </ComboboxItem>
            )}
          </ComboboxList>
        </ComboboxContent>
      </Combobox>
    </Field>
  );
}

/** A checkbox with its label after it. */
function CheckboxRow({
  label,
  isChecked,
  onChange,
}: {
  label: string;
  isChecked: boolean;
  onChange: (isChecked: boolean) => void;
}) {
  const id = useId();
  return (
    <Field orientation="horizontal">
      <Checkbox
        id={id}
        checked={isChecked}
        onCheckedChange={checked => {
          onChange(checked);
        }}
      />
      <FieldLabel htmlFor={id}>{label}</FieldLabel>
    </Field>
  );
}
