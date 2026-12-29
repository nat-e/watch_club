import {expect} from 'e2e';
import {createUser, finishEpisode} from '../api.ts';
import {TV_SHOW, tvShowEpisode} from '../catalog.ts';
import type {ScreenPlay} from '../fake-screen.ts';
import {test} from '../fixtures.ts';

/** An Episode, which plays from its first minute */
const PLAY: ScreenPlay = {
  ...tvShowEpisode(5),
  kind: 'tv',
  screenName: 'Living Room',
  positionSeconds: 60,
};

// Home stays open until the last step: nothing reloads it
test('Home follows what everyone watches, and shows what is new', {timeout: 300_000}, async ({
  signedIn: _,
  button,
  closePopup,
  contentTitle,
  platform,
  playOnScreen,
  revealPosterAction,
  screen,
  user,
}) => {
  const contentRole = platform === 'web' ? 'link' : 'button';
  const watchingNow = (name: string) =>
    screen.getByRole(contentRole, new RegExp(`${TV_SHOW.title}\\W*${name} · S01E05`));

  await test.step('Home shows what another User watches, then that they finished it', async () => {
    const friend = await createUser();
    await playOnScreen(PLAY, friend);
    await screen.scrollUntilVisible(watchingNow(friend.username));

    // They leave Watching Now as another Screen plays the end
    await finishEpisode(friend, tvShowEpisode(5));
    await expect(watchingNow(friend.username)).not.toBeVisible();
    await screen.scrollUntilVisible(
      screen.getByText(`${friend.username} watched ${TV_SHOW.title} S01E05`),
    );
  });

  await test.step("Watching Now shows the User's own TV, until it stops", async () => {
    const screenBar = screen.getByRole(contentRole, new RegExp(`${TV_SHOW.title}.*Living Room`));
    const tv = await playOnScreen(PLAY);
    // An Emulator that just started is slow to show changes. Scrolling before the Screen bar shows
    // would go past the row
    await expect(screenBar).toBeVisible({timeout: 30_000});
    await screen.scrollTo('top');
    await screen.scrollUntilVisible(watchingNow('You'));

    tv.disconnect();
    await expect(watchingNow('You')).not.toBeVisible({timeout: 30_000});
    // It moves the tab bar as it leaves
    await expect(screenBar).not.toBeVisible();
  });

  await test.step('Continue Watching asks which version to play', async () => {
    // Before the row shows: a list that still bounces takes the tap for itself
    await screen.scrollTo('top');
    await finishEpisode(user, tvShowEpisode(1));
    const playButton = button('Play S01E02');
    await expect(playButton).toBeVisible();
    await playButton.tap();
    await expect(screen.getByRole('radio')).toHaveCount(2);
    await closePopup();
  });

  await test.step('Hiding the TV Show takes it out of Continue Watching', async () => {
    await screen.getByRole('button', `Hide ${TV_SHOW.title}`).tap();
    await expect(button('Play S01E02')).not.toBeVisible();
  });

  await test.step('Home shows what is new in the Library, and opens it', async () => {
    // The last Movie that the seed's import of the dev catalog adds
    const newestMovie = screen.getByRole(contentRole, /^White Zombie\b/);
    await screen.scrollUntilVisible(newestMovie);
    await revealPosterAction(newestMovie, screen.getByRole('button', 'Play White Zombie'));
    // In its corner, as Play is in its middle
    await newestMovie.tap({position: {x: 16, y: 16}});
    // It opens in Browse, which loads first
    await expect(contentTitle('White Zombie')).toBeVisible({timeout: 30_000});
  });
});
