import {expect} from 'e2e';
import {createUser, finishEpisode, markEpisodeWatched} from '../api.ts';
import {TV_SHOW, tvShowEpisode} from '../catalog.ts';
import {test} from '../fixtures.ts';

test('A User marks a TV Show as watched, and sees who else watched it', async ({
  signedIn: _,
  button,
  openContent,
  platform,
  screen,
  user,
}) => {
  const markAsWatched = screen.getByRole('button', 'Mark as watched');
  // A tile says "lea_1a2b3c4d", "Watching" and "5 seconds ago", after its avatar's initial on web
  const watcher = (name: string, badge: string) => {
    const tile = new RegExp(`${name}\\W*${badge}\\W*(now|\\d+ \\w+ ago)`);
    return platform === 'web'
      ? screen.getByRole('listitem').filter({hasText: tile})
      : screen.getByLabel(tile);
  };

  const friend = await createUser();
  await finishEpisode(friend, tvShowEpisode(5));
  await markEpisodeWatched(user, tvShowEpisode(6));

  await test.step('Play waits for a missing Episode', async () => {
    await openContent(TV_SHOW);
    await expect(button('Play S01E07')).toBeVisible();
    await expect(screen.getByText("S01E07 isn't available yet.").first()).toBeVisible();
  });

  await test.step('Marking the TV Show as watched makes Play start it over', async () => {
    await markAsWatched.tap();
    await expect(screen.getByRole('button', 'Watched')).toBeVisible();
    await expect(button('Play S01E01')).toBeVisible();
  });

  await test.step('The page lists the User and the other one who watched it', async () => {
    await screen.scrollUntilVisible(watcher('You', 'Watched'));
    await expect(watcher(friend.username, 'Watching')).toBeVisible();
  });

  await test.step('Unticking an Episode makes the TV Show not watched', async () => {
    const episodes = screen.getByRole('button', 'Episodes');
    // Up to the top first: scrolling back to the button could stop with it under the navigation bar
    await screen.scrollTo('top');
    await screen.scrollUntilVisible(episodes);
    await episodes.tap();
    await screen.getByRole(platform === 'web' ? 'button' : 'checkbox', 'Watched episode 1').tap();
    await expect(markAsWatched.first()).toBeVisible();
  });
});
