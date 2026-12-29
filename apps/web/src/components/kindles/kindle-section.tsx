import {useMutation, useQuery} from '@tanstack/react-query';
import type {Kindle} from '@watchclub/api';
import {
  kindlesQuery,
  removeKindleMutation,
  useEditKindleFormOptions,
} from '@watchclub/core/kindles/kindles';
import {EllipsisVerticalIcon, PencilIcon, PlusIcon, TabletIcon, Trash2Icon} from 'lucide-react';
import {useState} from 'react';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner';
import {useAppForm} from '@/components/forms/form';
import {KindleSetup} from '@/components/kindles/kindle-setup';
import {SettingsSection} from '@/components/layouts/settings-section';
import {Button} from '@/components/ui/button';
import {
  Dialog,
  DialogClose,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';

/**
 * The User's Kindles in Settings, which they add, change and remove. It only shows once the Instance
 * can send Books.
 */
export function KindleSection() {
  const {t} = useTranslation('core');
  const {data} = useQuery(kindlesQuery);
  const [isAdding, setIsAdding] = useState(false);
  if (data === undefined || data.sender_address === null) {
    return null;
  }

  const {sender_address: senderAddress, kindles} = data;
  return (
    <SettingsSection
      title={t($ => $.core.kindles.title)}
      description={t($ => $.core.kindles.description)}
    >
      <div className="flex flex-col items-start gap-4">
        {kindles.length > 0 && (
          <ul className="flex w-full flex-col divide-y">
            {kindles.map(kindle => (
              <li key={kindle.id} className="flex items-center gap-3 py-3 first:pt-0">
                <TabletIcon className="size-5 shrink-0 text-muted-foreground" />
                <span className="flex min-w-0 flex-1 flex-col">
                  <span className="truncate font-semibold">{kindle.name}</span>
                  <span className="truncate text-sm text-muted-foreground">{kindle.address}</span>
                </span>
                <KindleMenu kindle={kindle} />
              </li>
            ))}
          </ul>
        )}
        <Button
          variant="secondary"
          onClick={() => {
            setIsAdding(true);
          }}
        >
          <PlusIcon />
          {t($ => $.core.kindles.add)}
        </Button>
      </div>
      <Dialog open={isAdding} onOpenChange={setIsAdding}>
        <DialogContent className="max-h-[calc(100svh-2rem)] grid-cols-1 gap-4 overflow-y-auto">
          <DialogHeader className="pr-8">
            <DialogTitle>{t($ => $.core.kindles.connectTitle)}</DialogTitle>
          </DialogHeader>
          <KindleSetup
            senderAddress={senderAddress}
            submitLabel={t($ => $.core.kindles.connect)}
            asksName
            onConnected={() => {
              setIsAdding(false);
            }}
          />
        </DialogContent>
      </Dialog>
    </SettingsSection>
  );
}

/** The menu that changes a Kindle, or removes it at once: the User can connect it again. */
function KindleMenu({kindle}: {kindle: Kindle}) {
  const {t} = useTranslation('core');
  const [isEditing, setIsEditing] = useState(false);
  const removeKindle = useMutation(removeKindleMutation);

  // Awaited, as the mutation's callbacks don't run once the Kindle, with this menu, left the list
  const remove = async () => {
    try {
      await removeKindle.mutateAsync(kindle.id);
    } catch {
      toast.error(t($ => $.core.errors.somethingWentWrong));
      return;
    }
    toast.success(t($ => $.core.kindles.removed));
  };

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <Button
              variant="secondary"
              size="icon"
              aria-label={t($ => $.core.kindles.actionsFor, {name: kindle.name})}
            />
          }
        >
          <EllipsisVerticalIcon />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" className="w-auto">
          <DropdownMenuItem
            onClick={() => {
              setIsEditing(true);
            }}
          >
            <PencilIcon />
            {t($ => $.core.kindles.edit)}
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            variant="destructive"
            onClick={() => {
              void remove();
            }}
          >
            <Trash2Icon />
            {t($ => $.core.kindles.remove)}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Dialog open={isEditing} onOpenChange={setIsEditing}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>{t($ => $.core.kindles.editTitle)}</DialogTitle>
          </DialogHeader>
          {/* In the dialog's content, so that each opening starts with the Kindle as it is */}
          <EditKindleForm
            kindle={kindle}
            onSaved={() => {
              setIsEditing(false);
            }}
          />
        </DialogContent>
      </Dialog>
    </>
  );
}

/** The form that changes a Kindle's name and address. */
function EditKindleForm({kindle, onSaved}: {kindle: Kindle; onSaved: () => void}) {
  const {t} = useTranslation('core');
  const form = useAppForm(useEditKindleFormOptions(kindle, onSaved));

  return (
    <form.AppForm>
      <form.Form className="flex flex-col gap-6">
        <form.Field name="name">
          {field => <field.TextField label={t($ => $.core.kindles.name)} autoComplete="off" />}
        </form.Field>
        <form.Field name="address">
          {field => (
            <field.TextField
              label={t($ => $.core.kindles.address)}
              type="email"
              autoComplete="off"
            />
          )}
        </form.Field>
        <form.FormError />
        <DialogFooter>
          <DialogClose render={<Button variant="secondary" />}>
            {t($ => $.core.controls.cancel)}
          </DialogClose>
          <form.SubmitButton requiresChange>{t($ => $.core.settings.save)}</form.SubmitButton>
        </DialogFooter>
      </form.Form>
    </form.AppForm>
  );
}
