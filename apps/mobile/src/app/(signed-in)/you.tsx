import {FieldGroup, ListItem, RNHostView, Text} from '@expo/ui';
import {useMutation} from '@tanstack/react-query';
import {useCurrentUser} from '@watchclub/core/accounts/current-user';
import {useTranslation} from 'react-i18next';
import {Platform} from 'react-native';
import {useCSSVariable} from 'uniwind';
import {useAppUpdate} from '@/app-update';
import {useProfilePictureRows} from '@/components/accounts/profile-picture-rows';
import {UserAvatar} from '@/components/accounts/user-avatar';
import {ListScreen} from '@/components/layouts/list-screen';
import {useOpenDownload} from '@/components/library/download-button';
import {linkRow} from '@/components/lists/link-row';
import {useSessionStore} from '@/session';

/**
 * You: who the User is, with their Profile Picture to change, the app's update, if any, the link to
 * Settings, and signing out.
 */
export default function You() {
  const {t} = useTranslation(['core', 'mobile']);
  const user = useCurrentUser();
  const sessionStore = useSessionStore();
  const signOut = useMutation({mutationFn: () => sessionStore.signOut()});
  const destructive = useCSSVariable('--color-destructive');
  const update = useAppUpdate();
  const openDownload = useOpenDownload();
  const profilePictureRows = useProfilePictureRows();
  const avatar = <UserAvatar user={user} size="lg" />;

  return (
    <ListScreen>
      <FieldGroup.Section>
        <ListItem
          // On iOS, the row hosts React Native views by itself
          leading={
            Platform.OS === 'android' ? <RNHostView matchContents>{avatar}</RNHostView> : avatar
          }
          supportingText={
            user.is_instance_administrator ? t($ => $.core.user.instanceAdministrator) : undefined
          }
        >
          {user.username}
        </ListItem>
        {profilePictureRows}
      </FieldGroup.Section>
      {update !== null && (
        <FieldGroup.Section>
          <ListItem
            supportingText={t($ => $.mobile.update.version, {version: update.version})}
            onPress={() => {
              openDownload(update.downloadUrl);
            }}
          >
            {t($ => $.mobile.update.updateApp)}
          </ListItem>
        </FieldGroup.Section>
      )}
      <FieldGroup.Section>
        {linkRow({label: t($ => $.core.settings.title), href: '/settings'})}
      </FieldGroup.Section>
      <FieldGroup.Section>
        <ListItem
          onPress={
            signOut.isPending
              ? undefined
              : () => {
                  signOut.mutate();
                }
          }
        >
          <Text textStyle={{color: String(destructive)}}>{t($ => $.core.user.signOut)}</Text>
        </ListItem>
      </FieldGroup.Section>
    </ListScreen>
  );
}
