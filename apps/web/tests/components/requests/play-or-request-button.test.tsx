// @vitest-environment jsdom

import type {LibraryOffer} from '@watchclub/core/contents/play-state';
import {createI18n} from '@watchclub/core/l10n';
import type {RequestOffer} from '@watchclub/core/requests/requests';
import type {ComponentProps} from 'react';
import {renderToStaticMarkup} from 'react-dom/server';
import {I18nextProvider} from 'react-i18next';
import {describe, expect, it} from 'vitest';
import {OfferButton} from '@/components/requests/play-or-request-button';

const REASON = 'This instance cannot request books';

/** Request, for a Book that no Source can download. */
const NOT_REQUESTABLE: RequestOffer = {
  kind: 'request',
  label: 'Request',
  labelWithTitle: 'Request Comet',
  action: null,
  disabledReason: REASON,
};

/** Play, for a TV Show whose next Episode isn't in the Library. */
const MISSING_EPISODE: LibraryOffer = {
  kind: 'play',
  label: 'Play S01E04',
  labelWithTitle: 'Play S01E04 of Comet',
  episode: 'S01E04',
  mediaId: null,
  disabledReason: 'S01E04 is missing',
};

/** Returns the page with only the offer's button, at this size. */
function show(
  offer: LibraryOffer | RequestOffer,
  size: ComponentProps<typeof OfferButton>['size'],
): HTMLElement {
  const page = document.createElement('div');
  page.innerHTML = renderToStaticMarkup(
    <I18nextProvider i18n={createI18n('en-US')}>
      <OfferButton offer={offer} size={size} />
    </I18nextProvider>,
  );
  return page;
}

describe('OfferButton', () => {
  it.each(['lg', 'default', 'icon', 'poster'] as const)(
    'disables Request at the size %s, with the reason in its tooltip and for screen readers',
    size => {
      const page = show(NOT_REQUESTABLE, size);

      const button = page.querySelector('button');
      expect(button?.disabled).toBe(true);
      // Around the button, which gets no pointer while it's disabled
      expect(button?.parentElement?.title).toBe(REASON);
      const description = page.querySelector(`[id="${button?.getAttribute('aria-describedby')}"]`);
      expect(description?.textContent).toBe(REASON);
      expect(description?.className).toBe('sr-only');
    },
  );

  it('shows under a wide Play that the next Episode is missing', () => {
    const page = show(MISSING_EPISODE, 'lg');

    const button = page.querySelector('button');
    const description = page.querySelector(`[id="${button?.getAttribute('aria-describedby')}"]`);
    expect(description?.textContent).toBe(MISSING_EPISODE.disabledReason);
    expect(description?.className).not.toContain('sr-only');
  });

  it('gives no reason while the app loads what the Content offers', () => {
    const page = show({...NOT_REQUESTABLE, disabledReason: null}, 'lg');

    const button = page.querySelector('button');
    expect(button?.disabled).toBe(true);
    expect(button?.hasAttribute('aria-describedby')).toBe(false);
    expect(page.querySelector('[title]')).toBeNull();
  });
});
