import type {FeedEntryRow} from '@watchclub/core/activity-feed/activity-feed';
import {createI18n} from '@watchclub/core/l10n';
import {renderToStaticMarkup} from 'react-dom/server';
import {I18nextProvider} from 'react-i18next';
import {describe, expect, it} from 'vitest';
import {FeedSentence} from '@/components/activity-feed/activity-feed';

/** Returns the text of the sentence about a User who finished these Contents, as React shows it. */
function sentence(contentList: string, isYours = false): string {
  const entry: FeedEntryRow = {
    id: 'entry',
    // biome-ignore lint/style/useNamingConvention: the API's fields are snake_case
    user: {id: 'remy', username: 'remy', profile_picture_id: null},
    isYours,
    contentList,
    contents: [],
    moreCount: 0,
    time: '2 hours ago',
  };
  const html = renderToStaticMarkup(
    <I18nextProvider i18n={createI18n('en-US', 'test', {'en-US': {}, 'fr-FR': {}, 'pl-PL': {}})}>
      <FeedSentence entry={entry} />
    </I18nextProvider>,
  );
  return html.replaceAll(/<\/?span[^>]*>/g, '');
}

describe('FeedSentence', () => {
  it("names who watched what, or says that it's the User's own", () => {
    expect(sentence('Example Movie')).toBe('remy watched Example Movie');
    expect(sentence('Example Movie', /* isYours= */ true)).toBe('You watched Example Movie');
  });

  it('shows a title with `<` or `&` as it is', () => {
    // React escapes them in the page's HTML
    expect(sentence('Salt & Smoke, <name>, and 1 < 2 &amp;')).toBe(
      'remy watched Salt &amp; Smoke, &lt;name&gt;, and 1 &lt; 2 &amp;amp;',
    );
  });
});
