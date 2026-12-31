# WatchClub

A self-hosted media server for small private groups.

> [!WARNING]
> WatchClub is in early development (alpha). Expect bugs and breaking changes between releases until 1.0.

## Install

The image `ghcr.io/nat-e/watch_club` has a tag for each release, such as `0.2.0`, `latest` for the newest one, and `edge` for the latest unreleased changes. It listens on port 4000 and needs:

- A Postgres database, whose URL goes in `DATABASE_URL`. Versions 0.1 were another app: start with a new, empty database, as this one can't read theirs
- A [TMDB](https://www.themoviedb.org) account, where WatchClub finds movies and TV shows. Its API Read Access Token, from [your API settings](https://www.themoviedb.org/settings/api), goes in `TMDB_API_TOKEN`
- A [Hardcover](https://hardcover.app) account, where WatchClub finds books. Its API token, from [your API settings](https://hardcover.app/account/api), goes in `HARDCOVER_API_TOKEN`

It finds sports events on [sportarr.net](https://sportarr.net), which needs no account.

```sh
docker run --detach --publish 4000:4000 \
  --env DATABASE_URL=postgres://user:password@host:5432/watch_club \
  --env TMDB_API_TOKEN=your-token \
  --env HARDCOVER_API_TOKEN=your-token \
  --env ALLOW_REQUEST_ALL_CONTENT=false \
  --volume watch_club_data:/data \
  --volume watch_club_cache:/cache \
  ghcr.io/nat-e/watch_club:latest
```

`/data` holds the pictures that users add to their profile: back it up together with the database. It also holds the small pictures that the seek bars show, 5 to 15 MB per film, in its `thumbnails` folder, and what finds the intros of episodes, in its `fingerprints` folder. WatchClub makes both again when they're missing, so you can leave them out.

`/cache` holds the pieces of video the Player streams, which WatchClub keeps for 30 minutes: give it a few gigabytes, more for 4K, as [docs/playback/streaming.md](docs/playback/streaming.md) explains.

By default, users can only request works that are in the public domain in the United States or under a Creative Commons license, from a list that comes with WatchClub, which has no sports events yet. Some are still protected in other countries: check your own country's law. To let users request any content, set `ALLOW_REQUEST_ALL_CONTENT` to `true`.

Database migrations run on start.

WatchClub encrypts the secrets it stores, such as the API keys of Automation Apps, like Radarr, and the password of the mail server. By default, it uses a key written in its code, so anyone with a copy of the database can read them. To protect them, generate your own key with `openssl rand -base64 32` and put it in `ENCRYPTION_KEY`. When you set or change the key, enter them again.

To see what the server is doing, through its logs, OpenTelemetry or Sentry, read [docs/observability.md](docs/observability.md).

## Mobile app

WatchClub has an app for iPhones, iPads, and 64-bit Android phones and tablets.

To get it, open **Get the app** in your user menu, in the web app, and scan the QR code with your phone. The page helps you install the app, then opens it signed in. Your phone must reach your server at the address you opened it at.

The app offers to update when your server has a newer version. It can also update by itself:

- **On iPhone and iPad**, it installs through [TestFlight](https://testflight.apple.com), an app by Apple. Turn on automatic updates there: each version stops working after 90 days, so we publish the latest one again every two months. A new version can take a day or two to arrive, as Apple reviews it first
- **On Android**, it's in each [release](https://github.com/nat-e/watch_club/releases), as `watchclub-{version}.apk`. [Obtainium](https://obtainium.imranr.dev) can follow our releases and update it for you: turn on "Include prereleases"

Keep your server up to date too, as an app that's newer than its server may not work with it.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
