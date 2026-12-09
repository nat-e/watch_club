import {useQuery} from '@tanstack/react-query';
import type {Content} from '@watchclub/api';
import {
  MESSAGE_MAX_LENGTH,
  recipientsQuery,
  useRecommendFormOptions,
} from '@watchclub/core/conversations/conversations';
import {useRecommendedItToYou, useRecommendSummary} from '@watchclub/core/conversations/words';
import {MessagesSquareIcon, SendIcon} from 'lucide-react';
import {useId} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {UserAvatar} from '@/components/conversations/people';
import {useAppForm} from '@/components/forms/form';
import {Button} from '@/components/ui/button';
import {Checkbox} from '@/components/ui/checkbox';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {FieldError, FieldLegend, FieldSet} from '@/components/ui/field';

/**
 * The dialog that recommends a Content, as in the Phoenix app: the User picks one or several other
 * Users, writes why they'll love it if they want, and starts one Conversation with them all.
 */
export function RecommendDialog({
  content,
  recommenderIds,
  open,
  onOpenChange,
}: {
  content: Content;
  /** The Users who recommended the Content to the User, which the list marks */
  recommenderIds: ReadonlySet<string>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const {t} = useTranslation('core');
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{t($ => $.core.recommend.title, {title: content.title})}</DialogTitle>
          <DialogDescription>{t($ => $.core.recommend.description)}</DialogDescription>
        </DialogHeader>
        {/* In the dialog's content, so that each opening starts with nobody picked */}
        <RecommendForm
          content={content}
          recommenderIds={recommenderIds}
          onRecommended={() => {
            onOpenChange(false);
          }}
        />
      </DialogContent>
    </Dialog>
  );
}

/**
 * The form of the Recommend dialog: every other User, to pick, the text, and what recommending
 * starts.
 */
function RecommendForm({
  content,
  recommenderIds,
  onRecommended,
}: {
  content: Content;
  recommenderIds: ReadonlySet<string>;
  onRecommended: () => void;
}) {
  const {t} = useTranslation('core');
  const {data: recipients = []} = useQuery(recipientsQuery);
  const recommendedItToYou = useRecommendedItToYou(content.content_type);
  const recommendSummary = useRecommendSummary();
  const checkboxIdPrefix = useId();
  const form = useAppForm(
    useRecommendFormOptions(content.id, confirmation => {
      toast.success(confirmation);
      onRecommended();
    }),
  );

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        <form.Field name="recipientIds">
          {field => (
            <FieldSet data-invalid={field.errors.length > 0}>
              <FieldLegend className="sr-only">{t($ => $.core.recommend.people)}</FieldLegend>
              {/* Scrolls on its own, so the text stays in view. Only down: the checkboxes' wider
                  hit area would scroll it sideways */}
              <ul className="-mx-2 flex max-h-[45svh] flex-col overflow-x-hidden overflow-y-auto">
                {recipients.map(recipient => (
                  <li key={recipient.id}>
                    <label
                      htmlFor={`${checkboxIdPrefix}-${recipient.id}`}
                      className="flex cursor-pointer items-center gap-3 rounded-md p-2 transition-colors hover:bg-accent has-data-checked:bg-selected"
                    >
                      <UserAvatar user={recipient} />
                      <span className="flex min-w-0 flex-1 flex-col">
                        <span className="truncate text-sm font-semibold">{recipient.username}</span>
                        {recommenderIds.has(recipient.id) && (
                          <span className="truncate text-xs text-muted-foreground">
                            {recommendedItToYou}
                          </span>
                        )}
                      </span>
                      <Checkbox
                        id={`${checkboxIdPrefix}-${recipient.id}`}
                        checked={field.value.includes(recipient.id)}
                        onCheckedChange={isChecked => {
                          field.handleChange(
                            isChecked
                              ? [...field.value, recipient.id]
                              : field.value.filter(id => id !== recipient.id),
                          );
                        }}
                      />
                    </label>
                  </li>
                ))}
              </ul>
              {recipients.length === 0 && (
                <p className="text-sm text-muted-foreground">
                  {t($ => $.core.recommend.nobodyElse)}
                </p>
              )}
              <FieldError errors={field.errors} />
            </FieldSet>
          )}
        </form.Field>
        <form.Field name="text">
          {field => (
            <field.TextField
              label={t($ => $.core.recommend.textLabel)}
              placeholder={t($ => $.core.recommend.textPlaceholder)}
              autoComplete="off"
              maxLength={MESSAGE_MAX_LENGTH}
            />
          )}
        </form.Field>
        <form.Subscribe selector={state => state.values.recipientIds}>
          {recipientIds =>
            recipientIds.length > 0 && (
              <p className="flex items-center gap-2 text-sm text-muted-foreground">
                <MessagesSquareIcon className="size-4 shrink-0" />
                {recommendSummary(
                  recipients.filter(recipient => recipientIds.includes(recipient.id)),
                )}
              </p>
            )
          }
        </form.Subscribe>
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton>
            <SendIcon />
            {t($ => $.core.recommend.recommend)}
          </form.SubmitButton>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}
