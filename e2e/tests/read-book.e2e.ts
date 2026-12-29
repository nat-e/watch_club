import {stat} from 'node:fs/promises';
import {expect, type Locator} from 'e2e';
import {SENDER_ADDRESS} from '../api.ts';
import {test} from '../fixtures.ts';

/** The title of a Book of the dev catalog, which has an EPUB and an AZW3 of it */
const BOOK = 'Pride and Prejudice';

test('Read connects a Kindle, then sends the Book to it', async ({
  mailServer,
  signedIn: _,
  button,
  fill,
  openSection,
  platform,
  revealPosterAction,
  screen,
}) => {
  await openSection('Browse');
  await screen.getByRole('radio', 'Books').tap();
  const book = screen.getByRole(platform === 'web' ? 'link' : 'button', BOOK).first();
  await openReadPopUp(book, screen.getByRole('button', `Read ${BOOK}`).first(), revealPosterAction);

  // Only the EPUB has it: Kindles don't take an AZW3
  await expect(screen.getByText("AZW3 files can't be sent to a Kindle.")).toBeVisible();
  await screen.getByRole('button', 'Send to Kindle').tap();
  await expect(screen.getByText(SENDER_ADDRESS)).toBeVisible();
  await fill("Your Kindle's email address", 'ada@kindle.com');
  await button('Connect and send').tap();

  await expect(screen.getByRole('button', 'Sent')).toBeVisible();
  await expect(screen.getByText(SENDER_ADDRESS)).toBeVisible();
  expect(mailServer.emails).toHaveLength(1);
  const [email] = mailServer.emails;
  expect(email?.from).toBe(SENDER_ADDRESS);
  expect(email?.to).toBe('ada@kindle.com');
  expect(email?.fileName).toMatch(/Pride and Prejudice\.epub$/);
});

test('Read only downloads the files of a Book without a mail server', async ({
  signedIn: _,
  browser,
  openSection,
  platform,
  revealPosterAction,
  screen,
}) => {
  await openSection('Browse');
  await screen.getByRole('radio', 'Books').tap();
  const book = screen.getByRole(platform === 'web' ? 'link' : 'button', BOOK).first();
  await openReadPopUp(book, screen.getByRole('button', `Read ${BOOK}`).first(), revealPosterAction);

  await expect(screen.getByText('EPUB')).toBeVisible();
  await expect(screen.getByText('AZW3')).toBeVisible();
  await expect(screen.getByRole('button', 'Send to Kindle')).not.toBeVisible();
  const downloadLink = screen.getByRole('link', 'Download').first();
  await expect(downloadLink).toBeVisible();

  // The mobile app leaves downloads to the phone's browser
  if (browser !== undefined) {
    const download = await browser.waitForDownload(async () => {
      await downloadLink.tap();
    });
    expect(download.suggestedFilename).toMatch(/Pride and Prejudice\.(epub|azw3)$/);
    expect((await stat(download.absolutePath)).size).toBeGreaterThan(0);
  }
});

async function openReadPopUp(
  book: Locator,
  read: Locator,
  revealPosterAction: (poster: Locator, action: Locator) => Promise<void>,
): Promise<void> {
  await revealPosterAction(book, read);
  await read.tap();
}
