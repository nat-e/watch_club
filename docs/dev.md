# Development Environment

Install [mise](https://mise.jdx.dev) and Docker, then run the app:

1. Copy `.env.example` to `.env` and fill it in, then install the tools and dependencies: `mise trust && mise install && pnpm install`
2. Start Postgres in Docker: `pnpm dev:shared`
3. Create the database, and seed it with the `admin` user and the [dev catalog](#dev-catalog)'s Sources when it runs: `sqlx database setup --source apps/server/migrations && pnpm --filter server seed`
4. Run the server and the web app, and see them: `wt dev`. See [Dev processes](#dev-processes)

Sign in as `admin`, with the password `passw0rd`.

## Worktrees

We use [Worktrunk](https://worktrunk.dev) to work on several branches at once, each in its own worktree. `wt switch --create <branch>` creates and sets one up.

In each worktree, `pnpm dev` runs its own server and web app, on ports of their own. A worktree keeps its URL and database when it switches branches.

### Dev processes

[process-compose](https://f1bonacc1.github.io/process-compose/) runs each worktree's dev processes, which `process-compose.yaml` describes: it starts the shared Postgres unless it runs, generates the API client, and runs the server and the web app, which restart or reload on changes. Expo's dev server for the mobile app, `expo`, and the [architecture diagrams](architecture)' viewer, `c4`, are off by default.

- `pnpm dev` starts the server and the web app in the background, unless they run, and waits until they're ready
- `pnpm dev on expo` starts Expo too, and `pnpm dev off expo` stops it. Both take any component: `server`, `web`, `expo`, `c4`…
- `wt dev` shows them, after starting them unless they run: `s` starts the selected one, and `x` stops it. Quitting the view leaves them running
- `process-compose` controls them, and only reaches the current worktree's: `process-compose process restart server`, `process-compose process logs server`…
- `process-compose down` stops them, and so does removing the worktree. After changing `.env` or `process-compose.yaml`, run `process-compose down && pnpm dev`

### Database

Each worktree has its own database in the shared Postgres: a copy of the primary worktree's, with the branch's newer migrations. Only the primary worktree runs the seed: run it there again when the seed changes, and it adds what's missing. Data you add in a worktree stays in it, and removing the worktree deletes its database.

### Web app

Each worktree's web app runs at `http://<worktree>.localhost:<port>`, and `wt list` shows the URLs. Browsers keep cookies per domain, so each worktree has its own sessions. `wt open` opens the web app.

### Casting

In development, no TV is needed: the Player's Cast button, in Chrome, opens one in a window, with [an emulator](https://github.com/MattiasBuelens/chromecast-emulator) that Vite serves. It runs the same receiver page and the same code as a real TV, except that Chrome decodes the video. Allow pop-ups if Chrome blocks the window.

The Remote then works from any browser and any device. To try it in the mobile app, sign in to the simulator or the emulator as the same user, then cast from the web app: the Screen bar shows over the tabs, and opens the Remote.

Casting from the mobile app itself needs a real Chromecast, as Google's SDKs for phones have no emulator. The Cast button shows in development, and opens Google's list of TVs, but a TV can't load WatchClub from a development server. To try it all:

1. Run WatchClub [on HTTPS, where the TV can reach it](playback/casting.md#host-it-for-tvs), with the server's code of your branch
2. Register the Chromecast's serial number in the [Google Cast console](https://cast.google.com/publish): development builds use the test Cast app, which only opens on registered TVs
3. Run the app on a phone on the same Wi-Fi, and sign in at that address: the development app also takes one, until it restarts

### Mobile app

The mobile app runs in a development build made with `expo-dev-client`, not in Expo Go: Expo Go ships its own, older native libraries, so the app would behave differently. One build serves every worktree: it lists their dev servers, and you can switch between them. To build it for Android, install Android Studio, and set `JAVA_HOME` to its Java (`/Applications/Android Studio.app/Contents/jbr/Contents/Home` on macOS) and `ANDROID_HOME` to its SDK (`~/Library/Android/sdk`). Then connect a phone or start an emulator, and run `turbo run android --filter=mobile`: it starts the server and Expo's dev server first. To use a build that's already installed, run `pnpm dev on expo`. Rebuild it only when native code changes, such as `modules/google-cast`, which casts to TVs.

To sign in as a phone that scans the QR code of Get the app does, open the link in the running app, with a token from `POST /api/me/app-sign-in-link`:

```sh
link='watchclub://open?address=http%3A%2F%2Flocalhost%3A<web port>&token=<token>'
# The simulator
xcrun simctl openurl booted "$link"
# The emulator, which reaches the web app once adb forwards its port
adb reverse tcp:<web port> tcp:<web port>
adb shell am start -a android.intent.action.VIEW -d "'$link'"
```

In the simulator's Safari or the emulator's Chrome, `http://localhost:<web port>/get-app#token=<token>` shows the Get the app page, whose Open WatchClub opens the app too. A link that starts the app first asks which dev server to load. The app goes back to its dev server's Instance once it restarts.

## Logo

The logo is `packages/core/src/logo.svg`. After changing it, run `pnpm logo`: it makes the web app's and the mobile app's icons from it. Then build the mobile app again.

## Dev catalog

The repo comes with an optional catalog of free-licensed clips to try the app with: movies, TV shows and sports events in many codecs and formats, and a few public-domain ebooks. `pnpm catalog` downloads them from Git LFS (about 800 MB), and runs Radarr, Sonarr, Sportarr and Chaptarr with them, at `localhost:4103`, `4104`, `4105` and `4106`.

The worktrees share the catalog, so a change made in one worktree shows in all of them. `pnpm catalog:reset` undoes every change.

The apps start from a snapshot, which for Radarr, Sonarr and Sportarr comes from `mix dev.catalog.seed` in v0.1.18, the last version written in Elixir. WatchClub's seed, `pnpm --filter server seed`, adds the four apps and the catalog's folders of movies, TV shows, sports events and ebooks as Sources, and imports their files.

Chaptarr's snapshot was made by hand. To make it again, start an empty Chaptarr with the catalog at `/media`, and add `/media/chaptarr` as its ebook root folder, on its E-Book quality profile and Ebook Default metadata profile: Chaptarr adds the folder's authors and matches their files. Match the files it leaves unmapped in its Wanted > Manual Import, then copy its `/config`, without `MediaCover` and `logs`, to the `watch_club_rs_chaptarr_snapshot` volume, and put its API key in the seed's `catalog.rs`.

## End-to-end tests

`e2e/` holds the end-to-end tests, written with [e2e](https://e2e.com/docs). Each follows one core user flow from start to end, such as watching a TV Show, on the web app, an iOS Simulator and an Android Emulator. The rest is tested in `packages/core` and the server, where tests are faster.

`pnpm test:e2e` runs them all. Pass e2e's options to run fewer: `pnpm test:e2e --target web`, or one test, `pnpm test:e2e tests/account.e2e.ts`. Run them one at a time in a worktree: a second run would reset the test database, and delete the devices, under the first.

Each run starts this worktree's test stack in process-compose: a second server, web app and Expo dev server, on `E2E_PORT`, `E2E_WEB_PORT` and `E2E_METRO_PORT`, which keep running like the dev processes. They use a test database of their own, which each run copies from a template that the seed filled with the [dev catalog](#dev-catalog), so the catalog must be set up first. The first run, and the first after the seed or the migrations change, fill the template, which takes about a minute. Your dev database never changes.

The mobile tests run on a new Simulator and a new Emulator, without a window, which last as long as the run: they're named after the worktree in `E2E_DEVICE`, and deleted at the end. Worktrees can run their tests at the same time.

They install a development build that all the worktrees share, in the primary worktree's `tmp/mobile-builds`. When the native code changed since the last one, the run stops and asks for a new build: `turbo run build:ios --filter=mobile` or `turbo run build:android --filter=mobile`, which take a few minutes. Delete old builds from the folder when they take too much space.

Removing the worktree stops the test stack, and deletes the test database.

A failed test leaves a trace, a screenshot and a video under `e2e/.e2e/results/`.

## Release the apps

Merging release-please's pull request releases the mobile app and the server, with the same version.

### Android

CI builds the Android app, signs it, checks that its key is registered in [Android developer verification](https://developer.android.com/developer-verification), and attaches it to the GitHub release as `watchclub-{version}.apk`, then publishes the server's image. When a job fails, run it again: the image waits for the app. Phones only install apps from verified developers, unless their owner turns on a setting that takes a day: the key is registered to the project's account in the Android Developer Console.

Android only installs an update signed with the same key as the app it replaces, so losing the key means that nobody can update. CI reads it from two secrets of the `android-release` GitHub environment. Before a release, that environment must exist, with a rule that only lets `v*` tags use it: otherwise, GitHub creates it, open to every branch. Its secrets are:

- `ANDROID_KEYSTORE_BASE64`: the PKCS12 keystore that holds the key, and no other, in base64
- `ANDROID_KEYSTORE_PASSWORD`: its password
- `ANDROID_DEVELOPER_ID_STATUS_API_KEY`: a Google Cloud API key for the Android Developer ID Status API, which checks the registration

`turbo run build:android-release --filter=mobile` builds the same app on your computer, in `tmp/android-release`, without a signature. To install it, sign it with a key of your own, in the same two environment variables: `node apps/mobile/scripts/android-release.mjs sign`.

### iPhone and iPad

The iPhone release workflow builds the app, signs it, uploads it to TestFlight, adds it to every tester group and submits it to Apple's review, so testers get it once Apple approves it. The server's image doesn't wait for it. If the upload fails, run the whole workflow again, as Apple refuses a build number it already got. If only the last job fails, run that job again. TestFlight's builds stop working after 90 days, so the TestFlight renewal workflow runs the latest release's own workflow again every two months. GitHub stops scheduled workflows after 60 days without activity in the repository.

Apple keeps the certificate that signs the app, and CI only needs a key to its account. It reads it from the `ios-release` GitHub environment, which must exist before a release, with a rule that only lets `v*` tags use it. Its secrets are:

- `APP_STORE_CONNECT_KEY`: the content of the `.p8` file of an App Store Connect API team key with the Admin role, the only one that can use that certificate
- `APP_STORE_CONNECT_KEY_ID` and `APP_STORE_CONNECT_ISSUER_ID`: the IDs that App Store Connect shows with the key
- `APPLE_TEAM_ID`: the team's ID, in the membership details of the Apple Developer account

`turbo run build:ios-release --filter=mobile` builds the same app on your Mac, in `tmp/ios-release`, without a signature.

Apple refuses an app whose code can use the camera or Face ID without a text that says why. The packages we use can, so `app.json` has these texts, which say that WatchClub uses neither.
