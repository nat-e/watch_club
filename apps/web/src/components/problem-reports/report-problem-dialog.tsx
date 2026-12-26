import {Radio} from '@base-ui/react/radio';
import {RadioGroup} from '@base-ui/react/radio-group';
import type {ProblemCategory} from '@watchclub/api';
import {
  PROBLEM_COMMENT_MAX_LENGTH,
  type ReportedPlayback,
  useProblemCategories,
  useReportProblemFormOptions,
} from '@watchclub/core/problem-reports/problem-reports';
import {cn} from 'cn';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {useAppForm} from '@/components/forms/form';
import {PROBLEM_CATEGORY_ICONS} from '@/components/problem-reports/problem-category-icons';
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
import {Field, FieldError, FieldLabel, FieldLegend, FieldSet} from '@/components/ui/field';
import {Textarea} from '@/components/ui/textarea';

/**
 * The dialog that reports a problem with what a Screen plays, as in the Phoenix app: the User picks
 * what's wrong, and adds details if they want. It's open for as long as it's drawn.
 */
export function ReportProblemDialog({
  playback,
  initialCategory = null,
  onClose,
}: {
  /** The choices and the position that the Screen showed as the User opened it */
  playback: ReportedPlayback;
  /** The category picked at first */
  initialCategory?: ProblemCategory | null;
  /** Takes the dialog away, once it's reported or when the User leaves it */
  onClose: () => void;
}) {
  const {t} = useTranslation('core');
  return (
    <Dialog
      open
      onOpenChange={isOpen => {
        if (!isOpen) {
          onClose();
        }
      }}
    >
      <DialogContent className="max-h-[calc(100dvh-2rem)] overflow-y-auto">
        <DialogHeader>
          <DialogTitle>{t($ => $.core.reportProblem.title)}</DialogTitle>
          <DialogDescription>{t($ => $.core.reportProblem.description)}</DialogDescription>
        </DialogHeader>
        <ReportProblemForm
          playback={playback}
          initialCategory={initialCategory}
          onReported={onClose}
        />
      </DialogContent>
    </Dialog>
  );
}

function ReportProblemForm({
  playback,
  initialCategory,
  onReported,
}: {
  playback: ReportedPlayback;
  initialCategory: ProblemCategory | null;
  onReported: () => void;
}) {
  const {t} = useTranslation('core');
  const detailsId = useId();
  const errorId = useId();
  const form = useAppForm(
    useReportProblemFormOptions(playback, initialCategory, confirmation => {
      toast.success(confirmation);
      onReported();
    }),
  );

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        <form.Field name="category">
          {field => (
            <CategoryPicker
              value={field.value}
              errors={field.errors}
              onChange={category => {
                field.handleChange(category);
              }}
            />
          )}
        </form.Field>
        <form.Field name="comment">
          {field => (
            <Field data-invalid={field.errors.length > 0}>
              <FieldLabel htmlFor={detailsId}>{t($ => $.core.reportProblem.details)}</FieldLabel>
              <Textarea
                id={detailsId}
                name={field.name}
                rows={3}
                placeholder={t($ => $.core.reportProblem.detailsPlaceholder)}
                maxLength={PROBLEM_COMMENT_MAX_LENGTH}
                aria-invalid={field.errors.length > 0}
                aria-describedby={field.errors.length > 0 ? errorId : undefined}
                value={field.value}
                onChange={event => {
                  field.handleChange(event.target.value);
                }}
                onBlur={field.handleBlur}
              />
              <FieldError id={errorId} errors={field.errors} />
            </Field>
          )}
        </form.Field>
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton>{t($ => $.core.reportProblem.send)}</form.SubmitButton>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}

/**
 * The kinds of problems, as tiles of which one is picked. Other is a slim row under them, so the vaguest
 * choice isn't the biggest.
 */
function CategoryPicker({
  value,
  errors,
  onChange,
}: {
  value: ProblemCategory | null;
  errors: Array<{message?: string}>;
  onChange: (category: ProblemCategory) => void;
}) {
  const {t} = useTranslation('core');
  const categories = useProblemCategories();
  const legendId = useId();

  return (
    <FieldSet data-invalid={errors.length > 0}>
      <FieldLegend id={legendId} variant="label">
        {t($ => $.core.reportProblem.whatsWrong)}
      </FieldLegend>
      <RadioGroup
        aria-labelledby={legendId}
        value={value}
        onValueChange={category => {
          if (category !== null) {
            onChange(category);
          }
        }}
        className="grid grid-cols-2 gap-related"
      >
        {categories.map(({category, name}) => {
          const Icon = PROBLEM_CATEGORY_ICONS[category];
          const isOther = category === 'other';
          return (
            <Radio.Root
              key={category}
              value={category}
              className={cn(
                'group/category flex cursor-pointer items-center justify-center gap-related rounded-control border border-input text-center text-sm font-semibold transition-colors outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring data-checked:border-primary-border data-checked:bg-primary-subtle data-checked:text-primary',
                isOther ? 'col-span-2 p-related' : 'flex-col p-group',
              )}
            >
              <Icon
                className={cn(
                  'shrink-0 text-muted-foreground group-data-checked/category:text-primary',
                  isOther ? 'size-4' : 'size-6',
                )}
              />
              {name}
            </Radio.Root>
          );
        })}
      </RadioGroup>
      <FieldError errors={errors} />
    </FieldSet>
  );
}
