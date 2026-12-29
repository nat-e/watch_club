import {stat} from 'node:fs/promises';
import {expect} from 'e2e';
import {SENDER_ADDRESS} from '../api.ts';
import {test} from '../fixtures.ts';

/** The title of a Book of the dev catalog, which has an EPUB and an AZW3 of it */
const BOOK = 'Pride and Prejudice';

test('A User downloads a Book, then sends it to their Kindle', async ({
  signedIn: _,
  browser,
  button,
  closePopup,
  fill,
  openSection,
  platform,
  revealPosterAction,
  screen,
  startMailServer,
}) => {
  const readButton = screen.getByRole('button', `Read ${BOOK}`).first();
  const sendButton = screen.getByRole('button', 'Send to Kindle');
  const downloadLink = screen.getByRole('link', 'Download').first();
  const openReadPopup = async () => {
    const book = screen.getByRole(platform === 'web' ? 'link' : 'button', BOOK).first();
    await revealPosterAction(book, readButton);
    await readButton.tap();
  };

  await test.step('Without a Mail Server, Read only downloads the files', async () => {
    await openSection('Browse');
    await screen.getByRole('radio', 'Books').tap();
    await openReadPopup();

    await expect(screen.getByText('EPUB')).toBeVisible();
    await expect(screen.getByText('AZW3')).toBeVisible();
    await expect(downloadLink).toBeVisible();
    await expect(sendButton).not.toBeVisible();
  });

  // The mobile app leaves downloads to the phone's browser
  if (browser !== undefined) {
    await test.step('Download saves the file', async () => {
      const saved = await browser.waitForDownload(async () => {
        await downloadLink.tap();
      });

      expect(saved.suggestedFilename).toMatch(/Pride and Prejudice\.(epub|azw3)$/);
      expect((await stat(saved.absolutePath)).size).toBeGreaterThan(0);
    });
  }

  await test.step('With a Mail Server, connecting a Kindle sends the Book to it', async () => {
    await closePopup();
    await expect(downloadLink).not.toBeVisible();
    const mailServer = await startMailServer();
    await openReadPopup();

    // Only the EPUB has Send to Kindle: Kindles don't take an AZW3
    await expect(screen.getByText("AZW3 files can't be sent to a Kindle.")).toBeVisible();
    await sendButton.tap();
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
});
