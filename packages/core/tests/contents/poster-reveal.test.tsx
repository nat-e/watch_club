// @vitest-environment jsdom
import {act} from 'react';
import {createRoot, type Root} from 'react-dom/client';
import {afterEach, beforeEach, describe, expect, it, vi} from 'vitest';
import {
  hideRevealedPoster,
  type PosterReveal,
  usePosterReveal,
} from '../../src/contents/poster-reveal';

/** The state of each poster on the screen, by its title */
const posters = new Map<string, PosterReveal>();

let root: Root;

function Poster({title}: {title: string}) {
  posters.set(title, usePosterReveal());
  return null;
}

/** Shows these posters, in place of those that showed. */
async function showPosters(...titles: string[]) {
  posters.clear();
  await act(() => {
    root.render(titles.map(title => <Poster key={title} title={title} />));
  });
}

/** Returns the poster with this title. */
function poster(title: string): PosterReveal {
  const state = posters.get(title);
  if (!state) {
    throw new Error(`the screen has no poster ${title}`);
  }
  return state;
}

/** Returns the titles of the revealed posters. */
function revealedTitles(): string[] {
  return [...posters].filter(([, {isRevealed}]) => isRevealed).map(([title]) => title);
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  root = createRoot(document.createElement('div'));
  await showPosters('A', 'B');
});

afterEach(async () => {
  await act(() => {
    root.unmount();
  });
  vi.unstubAllGlobals();
});

describe('usePosterReveal', () => {
  it('reveals one poster at a time', async () => {
    await act(() => {
      poster('A').reveal();
    });
    await act(() => {
      poster('B').reveal();
    });

    expect(revealedTitles()).toEqual(['B']);
  });

  it('leaves the revealed poster when another one hides', async () => {
    await act(() => {
      poster('A').reveal();
    });
    await act(() => {
      poster('B').reveal();
      poster('A').hide();
    });

    expect(revealedTitles()).toEqual(['B']);
  });

  it('hides the revealed poster, whichever it is', async () => {
    await act(() => {
      poster('A').reveal();
    });
    await act(hideRevealedPoster);

    expect(revealedTitles()).toEqual([]);
  });

  it('reveals another poster once the revealed one left the screen', async () => {
    await act(() => {
      poster('A').reveal();
    });
    await showPosters('B');
    await act(() => {
      poster('B').reveal();
    });

    expect(revealedTitles()).toEqual(['B']);
  });
});
