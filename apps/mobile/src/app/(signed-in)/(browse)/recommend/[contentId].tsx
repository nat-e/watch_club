import {FieldGroup, TextInput} from '@expo/ui';
import {useQuery} from '@tanstack/react-query';
import type {ContentType} from '@watchclub/api';
import {
  MESSAGE_MAX_LENGTH,
  recipientsQuery,
  useConversationsAbout,
  useRecommendFormOptions,
} from '@watchclub/core/conversations/conversations';
import {useRecommendedItToYou, useRecommendSummary} from '@watchclub/core/conversations/words';
import {Stack, useLocalSearchParams} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner-native';
import {useAppForm} from '@/components/forms/form';
import {EditScreen} from '@/components/layouts/edit-screen';
import {checkRows} from '@/components/lists/check-rows';
import {Feedback} from '@/components/text';

/**
 * Recommend, which a Content's screen opens over itself, under the Content's title: the User picks
 * one or several other Users, writes why they'll love it if they want, and starts one Conversation
 * with them all.
 */
export default function Recommend() {
  const {t} = useTranslation('core');
  const {contentId, title, contentType} = useLocalSearchParams<{
    contentId: string;
    title: string;
    contentType: ContentType;
  }>();
  const {data: recipients = []} = useQuery(recipientsQuery);
  const {recommenderIds} = useConversationsAbout(contentId);
  const recommendedItToYou = useRecommendedItToYou(contentType);
  const recommendSummary = useRecommendSummary();
  const form = useAppForm(
    useRecommendFormOptions(contentId, confirmation => {
      toast.success(confirmation);
    }),
  );

  // The fields wrap the screen, as its sections must be the list's own children
  return (
    <>
      <Stack.Screen options={{title: t($ => $.core.recommend.title, {title})}} />
      <form.Field name="recipientIds">
        {recipientsField => (
          <form.Field name="text">
            {textField => (
              <form.Subscribe selector={state => state.isSubmitting}>
                {isSubmitting => (
                  <EditScreen
                    saveLabel={t($ => $.core.recommend.recommend)}
                    save={async () => {
                      await form.handleSubmit();
                      if (!form.state.isSubmitSuccessful) {
                        throw new Error('the recommendation failed, which the screen shows');
                      }
                    }}
                    isSaving={isSubmitting}
                  >
                    <FieldGroup.Section>
                      {checkRows({
                        options: recipients.map(recipient => ({
                          value: recipient.id,
                          label: recipient.username,
                          description: recommenderIds.has(recipient.id)
                            ? recommendedItToYou
                            : undefined,
                        })),
                        value: recipientsField.value,
                        disabled: isSubmitting,
                        onChange: recipientIds => {
                          recipientsField.handleChange(recipientIds);
                        },
                      })}
                      <FieldGroup.SectionFooter>
                        <Feedback
                          error={recipientsField.errors[0]?.message}
                          hint={
                            recipients.length === 0
                              ? t($ => $.core.recommend.nobodyElse)
                              : recipientsField.value.length === 0
                                ? t($ => $.core.recommend.description)
                                : recommendSummary(
                                    recipients.filter(recipient =>
                                      recipientsField.value.includes(recipient.id),
                                    ),
                                  )
                          }
                        />
                      </FieldGroup.SectionFooter>
                    </FieldGroup.Section>
                    <FieldGroup.Section>
                      <TextInput
                        accessibilityLabel={t($ => $.core.recommend.textLabel)}
                        placeholder={t($ => $.core.recommend.textPlaceholder)}
                        multiline
                        editable={!isSubmitting}
                        onChangeText={text => {
                          textField.handleChange(text.slice(0, MESSAGE_MAX_LENGTH));
                        }}
                      />
                      <FieldGroup.SectionFooter>
                        <Feedback
                          error={textField.errors[0]?.message ?? form.state.errors[0]?.message}
                          hint={t($ => $.core.recommend.textLabel)}
                        />
                      </FieldGroup.SectionFooter>
                    </FieldGroup.Section>
                  </EditScreen>
                )}
              </form.Subscribe>
            )}
          </form.Field>
        )}
      </form.Field>
    </>
  );
}
