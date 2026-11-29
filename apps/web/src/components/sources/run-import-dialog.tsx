import {useMutation} from '@tanstack/react-query';
import type {MediaImport, SourceId} from '@watchclub/api';
import {AlreadyImportingError, mediaImportMutation} from '@watchclub/core/sources/sources';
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

/** The files an import brings in, the one most imports use first. */
const SCOPES: ReadonlyArray<MediaImport['scope']> = ['new_and_changed', 'all'];

/**
 * The dialog where the Instance Administrator runs an import for a Source: it starts as soon as
 * they choose which files it brings in.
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
  const scopeTexts = {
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

  const start = (scope: MediaImport['scope']) => {
    runImport.mutate(
      {id: sourceId, scope},
      {
        onSuccess: () => {
          onOpenChange(false);
          toast.success(t($ => $.web.sources.importStarted));
        },
        onError: error => {
          onOpenChange(false);
          toast.error(
            error instanceof AlreadyImportingError
              ? t($ => $.web.sources.alreadyImporting)
              : t($ => $.core.errors.somethingWentWrong),
          );
        },
      },
    );
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        <DialogHeader>
          <DialogTitle>{t($ => $.web.sources.importDialog.title)}</DialogTitle>
          <DialogDescription>{t($ => $.web.sources.importDialog.intro)}</DialogDescription>
        </DialogHeader>
        <p className="font-mono text-sm break-all">{place}</p>
        <div className="flex flex-col gap-3">
          {SCOPES.map((scope, index) => (
            <Button
              key={scope}
              variant={index === 0 ? 'default' : 'outline'}
              disabled={runImport.isPending}
              className="h-auto flex-col items-start gap-1 py-3 text-left whitespace-normal"
              onClick={() => {
                start(scope);
              }}
            >
              <span className="font-medium">{scopeTexts[scope].name}</span>
              <span className="text-xs opacity-80">{scopeTexts[scope].description}</span>
            </Button>
          ))}
        </div>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />} disabled={runImport.isPending}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
