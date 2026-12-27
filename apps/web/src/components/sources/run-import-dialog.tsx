import {useMutation} from '@tanstack/react-query';
import type {MediaImport, SourceId} from '@watchclub/api';
import {AlreadyImportingError, mediaImportMutation} from '@watchclub/core/sources/sources';
import {useState} from 'react';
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
import {Field, FieldContent, FieldDescription, FieldLabel, FieldTitle} from '@/components/ui/field';
import {RadioGroup, RadioGroupItem} from '@/components/ui/radio-group';

/** The files an import brings in, the one most imports want first. */
const SCOPES: ReadonlyArray<MediaImport['scope']> = ['new_and_changed', 'all'];

/** The files most imports bring in, which the dialog opens on. */
const DEFAULT_SCOPE: MediaImport['scope'] = 'new_and_changed';

/** The name and description of one choice of files an import can bring in. */
interface ScopeText {
  name: string;
  description: string;
}

/**
 * The dialog where the Instance Administrator runs an import for a Source: they choose which of
 * its files it brings in, then start it.
 */
export function RunImportDialog({
  sourceId,
  place,
  open,
  onOpenChange,
}: {
  sourceId: SourceId;
  /** The Source's folder or its app's address */
  place: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation(['web', 'core']);
  const runImport = useMutation(mediaImportMutation);
  const [scope, setScope] = useState<MediaImport['scope']>(DEFAULT_SCOPE);
  const scopeTexts: Record<MediaImport['scope'], ScopeText> = {
    // biome-ignore-start lint/style/useNamingConvention: the API's scopes are snake_case
    new_and_changed: {
      name: t($ => $.web.sources.importDialog.newAndChanged),
      description: t($ => $.web.sources.importDialog.newAndChangedDescription),
    },
    all: {
      name: t($ => $.web.sources.importDialog.allFiles),
      description: t($ => $.web.sources.importDialog.allFilesDescription),
    },
    // biome-ignore-end lint/style/useNamingConvention: the API's scopes are snake_case
  };

  // The dialog lives as long as its Source's card, so every import starts from the default choice
  const close = () => {
    setScope(DEFAULT_SCOPE);
    onOpenChange(false);
  };

  const start = () => {
    runImport.mutate(
      {id: sourceId, scope},
      {
        onSuccess: () => {
          close();
          toast.success(t($ => $.web.sources.importStarted));
        },
        onError: error => {
          close();
          toast.error(
            error instanceof AlreadyImportingError
              ? t($ => $.web.sources.alreadyImporting)
              : t($ => $.web.sources.importFailed),
          );
        },
      },
    );
  };

  return (
    <Dialog
      open={open}
      onOpenChange={isOpen => {
        if (!isOpen) {
          close();
        }
      }}
    >
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t($ => $.web.sources.importDialog.title)}</DialogTitle>
          <DialogDescription>{t($ => $.web.sources.importDialog.intro)}</DialogDescription>
        </DialogHeader>
        <p className="font-mono text-sm break-all">{place}</p>
        <RadioGroup
          value={scope}
          onValueChange={(chosen: MediaImport['scope']) => {
            setScope(chosen);
          }}
        >
          {SCOPES.map(option => (
            <FieldLabel key={option} htmlFor={`import-scope-${option}`}>
              <Field orientation="horizontal">
                <FieldContent>
                  <FieldTitle>{scopeTexts[option].name}</FieldTitle>
                  <FieldDescription>{scopeTexts[option].description}</FieldDescription>
                </FieldContent>
                <RadioGroupItem value={option} id={`import-scope-${option}`} />
              </Field>
            </FieldLabel>
          ))}
        </RadioGroup>
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />} disabled={runImport.isPending}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <Button disabled={runImport.isPending} onClick={start}>
            {t($ => $.web.sources.runImport)}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
