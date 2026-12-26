import {FieldGroup, TextInput} from '@expo/ui';
import {
  PROBLEM_COMMENT_MAX_LENGTH,
  useProblemCategories,
  useReportProblemFormOptions,
} from '@watchclub/core/problem-reports/problem-reports';
import {Stack} from 'expo-router';
import {useTranslation} from 'react-i18next';
import {toast} from 'sonner-native';
import {useAppForm} from '@/components/forms/form';
import {choiceRows} from '@/components/lists/choice-rows';
import {PROBLEM_CATEGORY_SYMBOLS} from '@/components/problem-reports/problem-category-symbols';
import {useReportedProblem} from '@/components/problem-reports/report-problem-route';
import {Feedback} from '@/components/text';

/**
 * Report a problem, which the Player and the Remote open over themselves: the User picks what's
 * wrong with the video, and adds details if they want.
 */
export default function ReportProblem() {
  const {t} = useTranslation('core');
  const {playback, initialCategory} = useReportedProblem();
  const categories = useProblemCategories();
  const form = useAppForm(
    useReportProblemFormOptions(playback, initialCategory, confirmation => {
      toast.success(confirmation);
    }),
  );

  // The fields wrap the screen, as its sections must be the list's own children
  return (
    <form.AppForm>
      <Stack.Screen options={{title: t($ => $.core.reportProblem.title)}} />
      <form.Field name="category">
        {categoryField => (
          <form.Field name="comment">
            {commentField => (
              <form.EditScreen saveLabel={t($ => $.core.reportProblem.send)}>
                {isSubmitting => (
                  <>
                    <FieldGroup.Section title={t($ => $.core.reportProblem.whatsWrong)}>
                      {choiceRows({
                        label: t($ => $.core.reportProblem.whatsWrong),
                        options: categories.map(({category, name}) => ({
                          value: category,
                          label: name,
                          symbol: PROBLEM_CATEGORY_SYMBOLS[category],
                        })),
                        value: categoryField.value,
                        disabled: isSubmitting,
                        onChange: category => {
                          categoryField.handleChange(category);
                        },
                      })}
                      <FieldGroup.SectionFooter>
                        <Feedback
                          error={categoryField.errors[0]?.message}
                          hint={t($ => $.core.reportProblem.description)}
                        />
                      </FieldGroup.SectionFooter>
                    </FieldGroup.Section>
                    <FieldGroup.Section>
                      <TextInput
                        accessibilityLabel={t($ => $.core.reportProblem.details)}
                        placeholder={t($ => $.core.reportProblem.detailsPlaceholder)}
                        multiline
                        maxLength={PROBLEM_COMMENT_MAX_LENGTH}
                        editable={!isSubmitting}
                        onChangeText={text => {
                          commentField.handleChange(text);
                        }}
                      />
                      <FieldGroup.SectionFooter>
                        <Feedback
                          error={commentField.errors[0]?.message ?? form.state.errors[0]?.message}
                          hint={t($ => $.core.reportProblem.details)}
                        />
                      </FieldGroup.SectionFooter>
                    </FieldGroup.Section>
                  </>
                )}
              </form.EditScreen>
            )}
          </form.Field>
        )}
      </form.Field>
    </form.AppForm>
  );
}
