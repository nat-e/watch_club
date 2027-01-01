# Changelog

## [0.3.5](https://github.com/nat-e/watch_club/compare/v0.3.4...v0.3.5) (2027-01-01)


### Features

* **accounts:** connect the iPhone and iPad app from the web app ([#339](https://github.com/nat-e/watch_club/issues/339)) ([0181ece](https://github.com/nat-e/watch_club/commit/0181ecee14be00a177a46302df6935444a7d8d18))

## [0.3.4](https://github.com/nat-e/watch_club/compare/v0.3.3...v0.3.4) (2026-12-31)


### Features

* **requests:** only allow requests for content that's free to share ([#345](https://github.com/nat-e/watch_club/issues/345)) ([7c1095c](https://github.com/nat-e/watch_club/commit/7c1095c1621a99a700fffef84c56d71b881b3838))


### Bug Fixes

* **mobile:** draw iPhone text fields in full width, in the app's colors ([#343](https://github.com/nat-e/watch_club/issues/343)) ([ab2de58](https://github.com/nat-e/watch_club/commit/ab2de58a0459f0b7ee15919f1f15334a6f018844))

## [0.3.3](https://github.com/nat-e/watch_club/compare/v0.3.2...v0.3.3) (2026-12-30)


### Features

* **mobile:** change the app's ID: on Android, install it again and delete the old one ([#342](https://github.com/nat-e/watch_club/issues/342)) ([d309f53](https://github.com/nat-e/watch_club/commit/d309f5362d0c2c6cc1def0defea476cf5498614c))
* **mobile:** release the iPhone app on TestFlight ([#338](https://github.com/nat-e/watch_club/issues/338)) ([df8e075](https://github.com/nat-e/watch_club/commit/df8e075bd96419013e07a1c086dbcb07847da6d2))

## [0.3.2](https://github.com/nat-e/watch_club/compare/v0.3.1...v0.3.2) (2026-12-29)


### Features

* give WatchClub a logo ([#336](https://github.com/nat-e/watch_club/issues/336)) ([041e919](https://github.com/nat-e/watch_club/commit/041e919db56d8db244c774a628f0d5b00a8ad53c))

## [0.3.1](https://github.com/nat-e/watch_club/compare/v0.3.0...v0.3.1) (2026-12-29)


### Features

* **accounts:** connect the mobile app from the web app ([#332](https://github.com/nat-e/watch_club/issues/332)) ([5e3af35](https://github.com/nat-e/watch_club/commit/5e3af35ee7b6e491741aaebe5ea93b9dd398c930))
* **mobile:** offer an update when the app is older than its Instance ([#334](https://github.com/nat-e/watch_club/issues/334)) ([d6c70cf](https://github.com/nat-e/watch_club/commit/d6c70cfe33c5501707a9c31ab824ba4d97d02d34))

## [0.3.0](https://github.com/nat-e/watch_club/compare/v0.2.1...v0.3.0) (2026-12-29)


### ⚠ BREAKING CHANGES

* **search:** search one Content Type at a time, starting on Browse's ([#328](https://github.com/nat-e/watch_club/issues/328))

### Features

* **home:** include yourself in Watching Now ([#321](https://github.com/nat-e/watch_club/issues/321)) ([250cd02](https://github.com/nat-e/watch_club/commit/250cd02732e0a3fa07a8607e62369858dda76860))
* **kindles:** send Books to a Kindle from their Read button ([#330](https://github.com/nat-e/watch_club/issues/330)) ([14e5627](https://github.com/nat-e/watch_club/commit/14e56274cc993fe778df84e8995ea1246bd91443))
* **library:** correct a track's language, forced and SDH by hand ([#318](https://github.com/nat-e/watch_club/issues/318)) ([ed69036](https://github.com/nat-e/watch_club/commit/ed690369f8fed0cba275825157f31d7c46b6cdeb))
* **mobile:** release a signed Android app with each version ([#331](https://github.com/nat-e/watch_club/issues/331)) ([2fa6294](https://github.com/nat-e/watch_club/commit/2fa6294e3a1d84d2172f4df3c55a2b6a944069c4))
* **search:** search one Content Type at a time, starting on Browse's ([#328](https://github.com/nat-e/watch_club/issues/328)) ([5860806](https://github.com/nat-e/watch_club/commit/58608069f2b5e8f9fc04f785a125a27bb8e5040f))


### Bug Fixes

* **library:** import the videos whose index or duration is missing ([#329](https://github.com/nat-e/watch_club/issues/329)) ([8a46a97](https://github.com/nat-e/watch_club/commit/8a46a97a1ae5143e3b19f41167ae287fdb16601d))
* **mobile:** stop reading the video's tracks while Android rebuilds them ([#323](https://github.com/nat-e/watch_club/issues/323)) ([ca66a18](https://github.com/nat-e/watch_club/commit/ca66a18dfa25aa934bb5614d43a2ec2d070d1b75))
* **playback:** give every Quality a usual name and size ([#322](https://github.com/nat-e/watch_club/issues/322)) ([1542f8f](https://github.com/nat-e/watch_club/commit/1542f8f389d7848bb7aa9a1747d49e9ee3faa48f))
* **playback:** name tracks after their language and region, and count Bokmål and Nynorsk as Norwegian ([#313](https://github.com/nat-e/watch_club/issues/313)) ([54601d3](https://github.com/nat-e/watch_club/commit/54601d31d70d6df0a720de5b19bd53860baaa039))
* **playback:** stay in fullscreen between Episodes, and keep Play's label short ([#324](https://github.com/nat-e/watch_club/issues/324)) ([8a43555](https://github.com/nat-e/watch_club/commit/8a435553c6adb2baaab056984215701f4c67c338))
* **playback:** stop converting the segments that nobody needs any more ([#317](https://github.com/nat-e/watch_club/issues/317)) ([2a2c49f](https://github.com/nat-e/watch_club/commit/2a2c49f9d1cd621a5a4597d7cf6ad3db2fbaba9d))
* **playlists:** keep scrolling on Android when the finger drifts sideways ([#316](https://github.com/nat-e/watch_club/issues/316)) ([77a9097](https://github.com/nat-e/watch_club/commit/77a909748da65a3cfe3c1febd64ddec1814f4b96))
* **requests:** have Chaptarr monitor and search for a Book it adds with a new author ([#327](https://github.com/nat-e/watch_club/issues/327)) ([1d27e34](https://github.com/nat-e/watch_club/commit/1d27e3433054a21a864c20dab3a6a37a72e9b78b))
* **requests:** show ready Content on the same poster card as Browse ([#319](https://github.com/nat-e/watch_club/issues/319)) ([96a1a42](https://github.com/nat-e/watch_club/commit/96a1a4226db4eb49eb4f4987d92a31b231b6d722))

## [0.2.1](https://github.com/nat-e/watch_club/compare/v0.2.0...v0.2.1) (2026-12-27)


### Features

* **mobile:** open You from the User's avatar, and give Requests a tab ([#315](https://github.com/nat-e/watch_club/issues/315)) ([c2d8994](https://github.com/nat-e/watch_club/commit/c2d8994f6f6b778d39894d90292a50fa4b0c88d7))
* **playback:** make every Player and TV one kind of Screen ([#300](https://github.com/nat-e/watch_club/issues/300)) ([30f2017](https://github.com/nat-e/watch_club/commit/30f2017e06f37c3f1641b07aeb93279fa6a7c3ca))
* **requests:** only request what a Source can download ([#305](https://github.com/nat-e/watch_club/issues/305)) ([c27526e](https://github.com/nat-e/watch_club/commit/c27526eb5a8bca892a7a3574b25eb816626f8562))


### Bug Fixes

* **mobile:** hide Android's navigation buttons in the Player ([#311](https://github.com/nat-e/watch_club/issues/311)) ([203ce94](https://github.com/nat-e/watch_club/commit/203ce94058a7fe19f4e89760c97c379f84256586))
* **web:** keep a scrolling row at its start when an item joins it first ([#312](https://github.com/nat-e/watch_club/issues/312)) ([3e2ccbc](https://github.com/nat-e/watch_club/commit/3e2ccbc5a824366700b8159f5973881dc1ff1b04))
* **web:** show the sidebar as a strip of icons on medium screens ([#309](https://github.com/nat-e/watch_club/issues/309)) ([5546845](https://github.com/nat-e/watch_club/commit/55468452113b388bfb9f98137a33abb8386d473c))

## [0.2.0](https://github.com/nat-e/watch_club/compare/v0.1.18...v0.2.0) (2026-12-27)


### ⚠ BREAKING CHANGES

* this is another app than versions 0.1. It has other settings, listed in the README, and can't read their database: start with a new, empty one.

### Features

* replace the Phoenix app with a Rust server, a React web app and an Expo app ([#304](https://github.com/nat-e/watch_club/issues/304)) ([4048275](https://github.com/nat-e/watch_club/commit/4048275582aacc77bd9eafe1e85cce8de7e37e6e))

## [0.1.18](https://github.com/nat-e/watch_club/compare/v0.1.17...v0.1.18) (2026-11-28)


### Features

* **i18n:** add Polish ([#176](https://github.com/nat-e/watch_club/issues/176)) ([58a550c](https://github.com/nat-e/watch_club/commit/58a550c2af725affc7884c5128f90bb7dfbf75dd))
* **media:** import new and changed files, subtitle files included, from every Media Source ([#177](https://github.com/nat-e/watch_club/issues/177)) ([a7b1144](https://github.com/nat-e/watch_club/commit/a7b11443cd0522c5b67ce74f962449fa12bfa47a))


### Bug Fixes

* **deps:** update dependency ash to v3.38.1 [security] ([#175](https://github.com/nat-e/watch_club/issues/175)) ([2534109](https://github.com/nat-e/watch_club/commit/2534109af0e652f89c86a2cc617926c91929f08e))
* **deps:** update dependency phoenix to v1.8.17 [security] ([#169](https://github.com/nat-e/watch_club/issues/169)) ([51ef421](https://github.com/nat-e/watch_club/commit/51ef42123a5a0c5c819808efc5c2335c9337619e))
* **deps:** update dependency phoenix_live_view to v1.2.14 [security] ([#170](https://github.com/nat-e/watch_club/issues/170)) ([b61201f](https://github.com/nat-e/watch_club/commit/b61201f19db63182fea649fd2961e1015f3645ec))

## [0.1.17](https://github.com/nat-e/watch_club/compare/v0.1.16...v0.1.17) (2026-11-20)


### Features

* **media:** import new files from every Radarr, Sonarr and Sportarr Media Source every 15 minutes ([#162](https://github.com/nat-e/watch_club/issues/162)) ([1aa1d8c](https://github.com/nat-e/watch_club/commit/1aa1d8cf196a0ce3afdaba0051fe9acfac77a953))
* **remote:** pick the Quality the TV plays, and report a problem ([#165](https://github.com/nat-e/watch_club/issues/165)) ([63f2610](https://github.com/nat-e/watch_club/commit/63f26103a6cece7c2b1dfe4af1476b8ca8907391))

## [0.1.16](https://github.com/nat-e/watch_club/compare/v0.1.15...v0.1.16) (2026-11-19)


### Bug Fixes

* **media:** never read a whole Matroska file at import ([#161](https://github.com/nat-e/watch_club/issues/161)) ([9035094](https://github.com/nat-e/watch_club/commit/90350946a711b1962d691880667ee3006020f740))
* **player:** make each player's next segments before it asks for them ([#157](https://github.com/nat-e/watch_club/issues/157)) ([a08f0cc](https://github.com/nat-e/watch_club/commit/a08f0cc0965cf5b7029acb534c012a25a34fc668))

## [0.1.15](https://github.com/nat-e/watch_club/compare/v0.1.14...v0.1.15) (2026-11-19)


### Features

* **player:** advertise Original's measured peak and average bit rates ([#156](https://github.com/nat-e/watch_club/issues/156)) ([0e1730c](https://github.com/nat-e/watch_club/commit/0e1730c9e816dd95e944464f8607086fb347af29))


### Bug Fixes

* **player:** stop the TV jumping back when the Remote reconnects ([#151](https://github.com/nat-e/watch_club/issues/151)) ([7886943](https://github.com/nat-e/watch_club/commit/7886943b901a9c5b82ccbc34ed8288f744ccaaba))

## [0.1.14](https://github.com/nat-e/watch_club/compare/v0.1.13...v0.1.14) (2026-11-17)


### Features

* **contents:** show the User as You in Who watched it ([#142](https://github.com/nat-e/watch_club/issues/142)) ([a12b2dc](https://github.com/nat-e/watch_club/commit/a12b2dc7746b88eede80ee728d33d107c8c66cbb))


### Bug Fixes

* **home:** show the Content's backdrop in Continue Watching, never the episode still ([#141](https://github.com/nat-e/watch_club/issues/141)) ([b8626dd](https://github.com/nat-e/watch_club/commit/b8626dd0cd9f5ca15a435006a6d504ffc8913afa))

## [0.1.13](https://github.com/nat-e/watch_club/compare/v0.1.12...v0.1.13) (2026-11-16)


### Features

* **dev:** seed dev with a catalog of free-licensed media ([#123](https://github.com/nat-e/watch_club/issues/123)) ([66e5e24](https://github.com/nat-e/watch_club/commit/66e5e2418f6a8a70e064ce039b382310190a1ba8))
* **player:** play Original as a copy of the file's video, cut on its keyframes ([#130](https://github.com/nat-e/watch_club/issues/130)) ([824b36b](https://github.com/nat-e/watch_club/commit/824b36b1e01436a838d14a65e0ea6ff72f8e538e))


### Bug Fixes

* **media:** count Text Tracks flagged forced as full from their lines per minute ([#127](https://github.com/nat-e/watch_club/issues/127)) ([578c616](https://github.com/nat-e/watch_club/commit/578c616508b0ad842e8be683c80948c471d0defe))
* **player:** a tap that shows the controls no longer presses the button under it ([#128](https://github.com/nat-e/watch_club/issues/128)) ([976db13](https://github.com/nat-e/watch_club/commit/976db13ca0719733ef4240c963c7dd70c9f8be90))
* **player:** seek when the User lets go of the progress bar ([#129](https://github.com/nat-e/watch_club/issues/129)) ([fa1f21f](https://github.com/nat-e/watch_club/commit/fa1f21f5fc0892b82757f3b776a74f47d3c5a0a0))

## [0.1.12](https://github.com/nat-e/watch_club/compare/v0.1.11...v0.1.12) (2026-11-13)


### Features

* **accounts:** users upload a profile picture instead of their letter avatar ([#117](https://github.com/nat-e/watch_club/issues/117)) ([a7228b9](https://github.com/nat-e/watch_club/commit/a7228b91e7f8290e12d09ab660aee72cafae7e2e))
* **media:** build Scrubbing Thumbnails from keyframes at the lowest CPU priority ([#122](https://github.com/nat-e/watch_club/issues/122)) ([ecb81fc](https://github.com/nat-e/watch_club/commit/ecb81fc8f7e62f23b6ec5f4a41c97dc17956efb4))
* **media:** read each Video's keyframes and codec profile at import ([#124](https://github.com/nat-e/watch_club/issues/124)) ([4826e34](https://github.com/nat-e/watch_club/commit/4826e34486009d3c2d4b9e8d9868563ec95c07a6))
* **player:** show one clearly named Text Track per language ([#121](https://github.com/nat-e/watch_club/issues/121)) ([e0f6bf0](https://github.com/nat-e/watch_club/commit/e0f6bf029626a7375d61bd6cac0a16fd80b1a671))


### Bug Fixes

* end the refresh of a deleted Media Source Request ([#115](https://github.com/nat-e/watch_club/issues/115)) ([32224a7](https://github.com/nat-e/watch_club/commit/32224a7e4a7b9f7f7bbafe67c60e981af322c494))
* **media-sources:** import files whose TV Show Episode TMDB doesn't list, and observe the import pipeline ([#119](https://github.com/nat-e/watch_club/issues/119)) ([29fdc10](https://github.com/nat-e/watch_club/commit/29fdc102a831ad096d7e3b6963829e17368d9665))
* **player:** keep subtitles in sync during long Playbacks ([#125](https://github.com/nat-e/watch_club/issues/125)) ([d7caff8](https://github.com/nat-e/watch_club/commit/d7caff8c416b10762c7981be0aa6a60fff980705))
* **player:** show the Cast button wherever Chrome can cast ([#120](https://github.com/nat-e/watch_club/issues/120)) ([f86cd00](https://github.com/nat-e/watch_club/commit/f86cd001b9bb4a134d881b34b5dc4d3714196b46))
* **requests:** say Not Released only before the release date ([#116](https://github.com/nat-e/watch_club/issues/116)) ([610cf72](https://github.com/nat-e/watch_club/commit/610cf72262d2833bf4ab657626313758c7955d6b))

## [0.1.11](https://github.com/nat-e/watch_club/compare/v0.1.10...v0.1.11) (2026-11-12)


### Features

* **home:** hide a title from Continue watching and Up next ([#108](https://github.com/nat-e/watch_club/issues/108)) ([18235b4](https://github.com/nat-e/watch_club/commit/18235b417d7fabfcc66f9bcd317922083b96b636))
* **home:** let titles leave Continue Watching on their own ([#109](https://github.com/nat-e/watch_club/issues/109)) ([54966b0](https://github.com/nat-e/watch_club/commit/54966b067bad32a68bf3ef7b4c2f0256053c20d6))
* rewrite the interface copy in English and French ([#114](https://github.com/nat-e/watch_club/issues/114)) ([e8d9346](https://github.com/nat-e/watch_club/commit/e8d93468d69ae516e21ee8efab48814857cb0605))


### Bug Fixes

* **browse:** keep the scroll position after going back from a Content page ([#113](https://github.com/nat-e/watch_club/issues/113)) ([b26b8f9](https://github.com/nat-e/watch_club/commit/b26b8f9c28055d542a0a7f44291a43c68899801f))
* **conversations:** make own Message bubbles and Send stand out ([#112](https://github.com/nat-e/watch_club/issues/112)) ([de8979f](https://github.com/nat-e/watch_club/commit/de8979ff9edad540004dbe0ddbab8df6a08f42ea))
* **home:** show Up next on the first screen, over the Continue watching spotlight ([#111](https://github.com/nat-e/watch_club/issues/111)) ([64fb1c6](https://github.com/nat-e/watch_club/commit/64fb1c69ba43ffdd37cc14373a244e4e76664a54))
* **media-sources:** link filesystem episode files by title, and every episode they hold ([#106](https://github.com/nat-e/watch_club/issues/106)) ([b8bf56d](https://github.com/nat-e/watch_club/commit/b8bf56d784fc4089cfd6ef790b5c0dab6b7d206c))

## [0.1.10](https://github.com/nat-e/watch_club/compare/v0.1.9...v0.1.10) (2026-11-12)


### Features

* **home:** show only finished plays in the Activity Feed ([#102](https://github.com/nat-e/watch_club/issues/102)) ([4c9d636](https://github.com/nat-e/watch_club/commit/4c9d636c707a8eaf2f4e487f23a055f88b81dc46))
* open the Content's page from the Up next card's title ([#103](https://github.com/nat-e/watch_club/issues/103)) ([3673d17](https://github.com/nat-e/watch_club/commit/3673d17ea0671708deef3c7783360acc1e79defc))


### Bug Fixes

* **media-sources:** speed up deleting a Media Source with many Media ([#101](https://github.com/nat-e/watch_club/issues/101)) ([67b37fd](https://github.com/nat-e/watch_club/commit/67b37fdb7fd40c8d5b38eebf9b98fcd133915022))

## [0.1.9](https://github.com/nat-e/watch_club/compare/v0.1.8...v0.1.9) (2026-11-12)


### Features

* play TV Show Episodes made of several files, and link Sonarr files by title ([#94](https://github.com/nat-e/watch_club/issues/94)) ([cca4619](https://github.com/nat-e/watch_club/commit/cca4619f3937310e00edfaf7a3ca729f3a85427d))

## [0.1.8](https://github.com/nat-e/watch_club/compare/v0.1.7...v0.1.8) (2026-11-12)


### Features

* keep Sports Events from flooding Browse and Home ([#99](https://github.com/nat-e/watch_club/issues/99)) ([e9887dd](https://github.com/nat-e/watch_club/commit/e9887dd8b5eb24e5108f1e1786b191a81c80a43a))
* **media:** delete a Media Source's Media along with it ([#91](https://github.com/nat-e/watch_club/issues/91)) ([7c8319c](https://github.com/nat-e/watch_club/commit/7c8319cdf3822d73d5b932c15f797dc891815801))
* **media:** rebuild thumbnails and Markers only when a file changes ([#92](https://github.com/nat-e/watch_club/issues/92)) ([6fe184b](https://github.com/nat-e/watch_club/commit/6fe184b99e0f294d181dd4ac0ede935f2e0f5817))
* **media:** rematch Media and choose what a Media Import processes ([#88](https://github.com/nat-e/watch_club/issues/88)) ([f93a1b1](https://github.com/nat-e/watch_club/commit/f93a1b128889ddd0fbace54fffcca4620c8a9c84))


### Bug Fixes

* **contents:** remove “You're watching it” from the episode list ([#95](https://github.com/nat-e/watch_club/issues/95)) ([f57634e](https://github.com/nat-e/watch_club/commit/f57634ee1a89e2f958511b89f6060b27ef974017))
* keep toasts above the phone tab bar ([#96](https://github.com/nat-e/watch_club/issues/96)) ([7dafc15](https://github.com/nat-e/watch_club/commit/7dafc15eca5b26fb9cdd7e7997af689921bd8721))
* **media:** remove a Movie's or TV Show's Media when Radarr or Sonarr deletes it with its files ([#93](https://github.com/nat-e/watch_club/issues/93)) ([ac27a00](https://github.com/nat-e/watch_club/commit/ac27a0033c2586aa33986281032043acc2958435))
* **search:** find titles by their words ([#90](https://github.com/nat-e/watch_club/issues/90)) ([a687735](https://github.com/nat-e/watch_club/commit/a687735cb1b9f0f169149f15e466ec1d0bc67396))
* **ui:** draw the clear button of search fields with the design system ([#98](https://github.com/nat-e/watch_club/issues/98)) ([c68f47e](https://github.com/nat-e/watch_club/commit/c68f47ea3d3db22c92ef90ad31122f0c4b42907c))
* **ui:** return focus to the opening button when a dialog closes ([#97](https://github.com/nat-e/watch_club/issues/97)) ([92f7017](https://github.com/nat-e/watch_club/commit/92f7017eac1286343c7b26411cdd7594b51341d7))

## [0.1.7](https://github.com/nat-e/watch_club/compare/v0.1.6...v0.1.7) (2026-11-10)


### Features

* **markers:** find a season's Markers together ([#86](https://github.com/nat-e/watch_club/issues/86)) ([65236a8](https://github.com/nat-e/watch_club/commit/65236a84e1ae8999e85c1f4ab6842ac11324154e))
* **observability:** add gauges of each job queue's backlog ([#81](https://github.com/nat-e/watch_club/issues/81)) ([f609702](https://github.com/nat-e/watch_club/commit/f609702be29bed7b51c9ba6a1153fc5f05ba0efd))
* sports events from Sportarr ([#87](https://github.com/nat-e/watch_club/issues/87)) ([d5188d7](https://github.com/nat-e/watch_club/commit/d5188d7b94679d925be17df2db7f38561bfdb397))
* **telemetry:** follow OpenTelemetry conventions and add LiveView metrics ([#82](https://github.com/nat-e/watch_club/issues/82)) ([7051876](https://github.com/nat-e/watch_club/commit/7051876681d2685ed52414c4a50f66cbdb3874e0))


### Bug Fixes

* **requests:** keep a TV Show On the way until every aired episode is in the Library ([#85](https://github.com/nat-e/watch_club/issues/85)) ([8607113](https://github.com/nat-e/watch_club/commit/86071134e3f22d4e9eb3a2a8b6eaae0179695d81))

## [0.1.6](https://github.com/nat-e/watch_club/compare/v0.1.5...v0.1.6) (2026-11-10)


### Features

* **player:** cast to a TV ([#77](https://github.com/nat-e/watch_club/issues/77)) ([71e7d89](https://github.com/nat-e/watch_club/commit/71e7d89fec82081642c3461b18ef7e76ff9b251f))

## [0.1.5](https://github.com/nat-e/watch_club/compare/v0.1.4...v0.1.5) (2026-11-10)


### Bug Fixes

* **telemetry:** keep reset tokens and Invitations out of telemetry ([#79](https://github.com/nat-e/watch_club/issues/79)) ([52b3a7b](https://github.com/nat-e/watch_club/commit/52b3a7bd69df066bd7bb7cc99ae0544cd4aa331a))


### Performance Improvements

* **contents:** refresh metadata by writing only what changed ([#78](https://github.com/nat-e/watch_club/issues/78)) ([6e8f0ed](https://github.com/nat-e/watch_club/commit/6e8f0ed422adb1f392bee48f12e32c95599935ba))

## [0.1.4](https://github.com/nat-e/watch_club/compare/v0.1.3...v0.1.4) (2026-11-09)


### Features

* **home:** restore Home with Up next, For You, Watching Now and the Activity Feed ([#76](https://github.com/nat-e/watch_club/issues/76)) ([8f36110](https://github.com/nat-e/watch_club/commit/8f361102fd8fbe1c2da0dd02eee0478c13c72fad))
* **media:** page through every Media in the Media Browser ([#74](https://github.com/nat-e/watch_club/issues/74)) ([2b0a536](https://github.com/nat-e/watch_club/commit/2b0a536347b9afddd6ad2498f35c0dc8599b6ddc))
* **player:** report a problem from the Player ([#75](https://github.com/nat-e/watch_club/issues/75)) ([12ae51c](https://github.com/nat-e/watch_club/commit/12ae51c68de01127b72f197b527d7c59e74ddea9))
* **player:** skip intros and play the next episode when the credits start ([#70](https://github.com/nat-e/watch_club/issues/70)) ([709a5d4](https://github.com/nat-e/watch_club/commit/709a5d4328bb3ccac5fa14f2e21724f028027c9e))


### Bug Fixes

* match filesystem movies that have no year in their file name ([#71](https://github.com/nat-e/watch_club/issues/71)) ([7e57dfd](https://github.com/nat-e/watch_club/commit/7e57dfd207efcb52cb92e25045e06b9100a136df))

## [0.1.3](https://github.com/nat-e/watch_club/compare/v0.1.2...v0.1.3) (2026-11-09)


### Features

* **contents:** download a Movie's or a TV Show Episode's original file ([#64](https://github.com/nat-e/watch_club/issues/64)) ([e88200c](https://github.com/nat-e/watch_club/commit/e88200c1f284b121d445dac93df25bcabcdda63c))
* restore audio and subtitle preferences ([#63](https://github.com/nat-e/watch_club/issues/63)) ([06a20b0](https://github.com/nat-e/watch_club/commit/06a20b0c07354aac08c7cc21c9c9b132e255d0f8))


### Bug Fixes

* index foreign keys for library queries ([#68](https://github.com/nat-e/watch_club/issues/68)) ([2765496](https://github.com/nat-e/watch_club/commit/27654962f8b75d37ddbfe2d13e8d8a9e27715c45))
* load the next page a screen before the end of infinite scroll lists ([#69](https://github.com/nat-e/watch_club/issues/69)) ([c514316](https://github.com/nat-e/watch_club/commit/c51431622f9e6d7e2f16f79b2a9605c3f8d4a023))
* **observability:** drop long-poll traces and tag socket metric by transport ([#67](https://github.com/nat-e/watch_club/issues/67)) ([8f9e300](https://github.com/nat-e/watch_club/commit/8f9e3002c1412da38cd31c44ed3e27245c8d21b0))

## [0.1.2](https://github.com/nat-e/watch_club/compare/v0.1.1...v0.1.2) (2026-11-09)


### Bug Fixes

* **contents:** store Content metadata and refresh it on page views and Media Imports ([#59](https://github.com/nat-e/watch_club/issues/59)) ([83a49cd](https://github.com/nat-e/watch_club/commit/83a49cd70a2c4f774d7df3a692cb5d1e3c4fb5c2))
* **observability:** correct metrics and reduce trace noise ([#62](https://github.com/nat-e/watch_club/issues/62)) ([b545fbd](https://github.com/nat-e/watch_club/commit/b545fbdd6a2f3f265c6880a0a090dbfcb7da8b84))
* **observability:** start the OTLP exporter before the SDKs in releases ([#61](https://github.com/nat-e/watch_club/issues/61)) ([7bc460c](https://github.com/nat-e/watch_club/commit/7bc460cb227b561151a0bba34beddbf5c04dd82c))
* **player:** play external subtitle files ([#58](https://github.com/nat-e/watch_club/issues/58)) ([38ae405](https://github.com/nat-e/watch_club/commit/38ae405e76499db4ecf22c0043c903ae9364df72))

## [0.1.1](https://github.com/nat-e/watch_club/compare/v0.1.0...v0.1.1) (2026-11-08)


### Features

* **observability:** add OpenTelemetry metrics, logs and traces ([#57](https://github.com/nat-e/watch_club/issues/57)) ([ce1a64b](https://github.com/nat-e/watch_club/commit/ce1a64b76749e7e072dc3be61499d5464b8e2cdd))


### Bug Fixes

* **media:** preserve subtitles with unknown codecs ([#55](https://github.com/nat-e/watch_club/issues/55)) ([f238c3d](https://github.com/nat-e/watch_club/commit/f238c3d4a81dce35cb801c8f50ad01c6c16ba9af))

## [0.1.0](https://github.com/nat-e/watch_club/compare/v0.1.0...v0.1.0) (2026-11-07)


### Features

* **auth:** return to the requested page after sign-in ([#34](https://github.com/nat-e/watch_club/issues/34)) ([f4745f3](https://github.com/nat-e/watch_club/commit/f4745f33ed8e818264e8d7a3ec3fd078a8e3b8dc))
* **browse:** filter and sort Browse ([#42](https://github.com/nat-e/watch_club/issues/42)) ([8e24ea9](https://github.com/nat-e/watch_club/commit/8e24ea9815fd0745b335871b0a37433a19b95efb))
* **browse:** filter Browse by genre ([#44](https://github.com/nat-e/watch_club/issues/44)) ([f19cfe2](https://github.com/nat-e/watch_club/commit/f19cfe2785ac40a01a5d8582bede3e669dd14b08))
* **browse:** replace Home with Browse and the new tabs ([#40](https://github.com/nat-e/watch_club/issues/40)) ([2a3cb26](https://github.com/nat-e/watch_club/commit/2a3cb266d57ba5801351d71b5942c32b60e4b872))
* **browse:** show ratings and filter Browse by them ([#45](https://github.com/nat-e/watch_club/issues/45)) ([19102da](https://github.com/nat-e/watch_club/commit/19102da4d23d4e16564cf48fdc9308d6302a0ec4))
* check the database in /health and report errors to Sentry ([#22](https://github.com/nat-e/watch_club/issues/22)) ([dc357a7](https://github.com/nat-e/watch_club/commit/dc357a7c95e262b6ea6de42b6101aaaf06211906))
* **contents:** replace the Movie and TV Show pages with one Content page ([#43](https://github.com/nat-e/watch_club/issues/43)) ([b5b0d76](https://github.com/nat-e/watch_club/commit/b5b0d764e3cd7440990693ccd10d23cf620fae61))
* **conversations:** recommend Content and talk about it in the Inbox ([#49](https://github.com/nat-e/watch_club/issues/49)) ([78546dc](https://github.com/nat-e/watch_club/commit/78546dcfe5c92ff96eaeb8d207657ed2cff253d3))
* hide books until they are supported ([#19](https://github.com/nat-e/watch_club/issues/19)) ([ff73fbf](https://github.com/nat-e/watch_club/commit/ff73fbfcf1da6c31f33124aada7a2115a1a4e847))
* **home:** spotlight, Up next and a grouped activity feed ([#31](https://github.com/nat-e/watch_club/issues/31)) ([40979ec](https://github.com/nat-e/watch_club/commit/40979ec6d1710dbfc73fc16378843f94c8152b73))
* **nav:** new app bar, phone tabs and search drop-down ([#35](https://github.com/nat-e/watch_club/issues/35)) ([f8f722c](https://github.com/nat-e/watch_club/commit/f8f722c301181ea819937457f9773137eb9e9549))
* **nav:** redesign the sidebar ([#32](https://github.com/nat-e/watch_club/issues/32)) ([b3a3dfe](https://github.com/nat-e/watch_club/commit/b3a3dfe1aef6b1bc56239bbe74208e6581ce6c42))
* **playlists:** turn lists into Playlists, with Share Playlist ([#48](https://github.com/nat-e/watch_club/issues/48)) ([6de5273](https://github.com/nat-e/watch_club/commit/6de52734ebf07d002a89e430ed3c71dfaa22518e))
* remove clubs ([#52](https://github.com/nat-e/watch_club/issues/52)) ([92dbadf](https://github.com/nat-e/watch_club/commit/92dbadf9f9fc742ef00a518f12ddae97a5870c97))
* **requests:** keep one Content Request per Content, with Get Notified ([#46](https://github.com/nat-e/watch_club/issues/46)) ([f6e3e0e](https://github.com/nat-e/watch_club/commit/f6e3e0e65495296703aabab9a9f4bc9c78d93bdc))
* **requests:** show Play, Request and request progress on Playlist Items and the Content page ([#54](https://github.com/nat-e/watch_club/issues/54)) ([9ff7af0](https://github.com/nat-e/watch_club/commit/9ff7af0355da75786c68e7f43caa199302013c4c))
* **requests:** show what's ready first on My Requests, with a badge ([#51](https://github.com/nat-e/watch_club/issues/51)) ([58e62bc](https://github.com/nat-e/watch_club/commit/58e62bccf4f8b9453816b65e3960adb4667fa940))
* **settings:** add the required TMDB attribution ([#24](https://github.com/nat-e/watch_club/issues/24)) ([69f5869](https://github.com/nat-e/watch_club/commit/69f586929d2078c85cdf7dfc54cbfd3718f5f37f))
* **ui:** apply Refactoring UI to the design system ([#30](https://github.com/nat-e/watch_club/issues/30)) ([19134b3](https://github.com/nat-e/watch_club/commit/19134b39919a186d9eeec5df8b4356dd63a7665b))


### Bug Fixes

* **deps:** update dependency ash_authentication to v4.15.1 [security] ([#38](https://github.com/nat-e/watch_club/issues/38)) ([190a8f3](https://github.com/nat-e/watch_club/commit/190a8f385aab41184bbbe951dba5f69a4e204d32))
* **i18n:** translate the remaining English text in French ([#21](https://github.com/nat-e/watch_club/issues/21)) ([0d9cb90](https://github.com/nat-e/watch_club/commit/0d9cb909976d943ec145337bc78a8e45684c0e64))
* make HTTPS work behind a TLS-terminating proxy ([#20](https://github.com/nat-e/watch_club/issues/20)) ([52a8f16](https://github.com/nat-e/watch_club/commit/52a8f16fa3254040d85c1bec6d98c09161d98875))
* make mix reset recreate the database ([c9eb38e](https://github.com/nat-e/watch_club/commit/c9eb38ea1864ccd1f7ba8e73526513a902d5b681))
* **player:** fail the segment cache cleanup instead of deleting live caches ([#23](https://github.com/nat-e/watch_club/issues/23)) ([e01bfb4](https://github.com/nat-e/watch_club/commit/e01bfb40b0553716d751125ac32e809aa7500d82))
* return an error for every 4xx response from TMDB ([#25](https://github.com/nat-e/watch_club/issues/25)) ([502cd93](https://github.com/nat-e/watch_club/commit/502cd9389a091de255ac37a0b6b3a5c5b15d11d2))
* show Servarr connection errors when adding or editing a source ([#26](https://github.com/nat-e/watch_club/issues/26)) ([3ec7a36](https://github.com/nat-e/watch_club/commit/3ec7a36c9e657eed74488439d91440d93948ccef))
* speed up Continue Watching for users with a long watch history ([#27](https://github.com/nat-e/watch_club/issues/27)) ([2b77cee](https://github.com/nat-e/watch_club/commit/2b77ceedf7776d6eb30b0f06d8c3179e147d432b))


### Miscellaneous Chores

* version releases as alpha until 1.0 ([ca6e3f5](https://github.com/nat-e/watch_club/commit/ca6e3f5b1a6d2cbee0bc0175ee19a530677b865e))
