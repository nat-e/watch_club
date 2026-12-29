# Kindle

Users can send the EPUB and PDF ebooks in the Library to their Kindle, from the Read button of a Book. Kindles receive files by email, so WatchClub needs a mail server to send them.

## Set up the mail server

The Instance Administrator enters it in Instance settings, under Email. Any mailbox that lets apps send emails works. For Gmail:

1. Turn on 2-Step Verification for the Google account, then create an [app password](https://myaccount.google.com/apppasswords).
2. Fill in the settings:
   - Sender address and Username: the Gmail address
   - Server: `smtp.gmail.com`
   - Port: `465`
   - Security: TLS
   - Password: the app password

WatchClub signs in to check the settings before it saves them.

Every User approves the sender address on Amazon. When it changes, they have to do it again.

## Connect a Kindle

Each User connects their Kindles in Settings, or the first time they send a Book. On Amazon, under Preferences, then Personal Document Settings, they add the sender address to the approved list, and find their Kindle's email address, which ends in `@kindle.com`.

## Limits

- Amazon doesn't take AZW3 and MOBI files by email, nor files over 50 MB. Users can still download them.
- Some mail servers take less: Gmail refuses ebooks over about 18 MB.
- Amazon doesn't tell WatchClub whether a Book arrived. When it doesn't, check that the sender address is on the approved list.
