# Casting to a TV

Users cast what they watch to a Chromecast, or to a TV with Google Cast, then control it with the Remote from any of their devices.

## Cast

The Player shows the cast icon in the mobile app, on iPhones and Android phones, and in Chrome, on a computer or an Android phone. The User picks a TV, which goes on from the same position, with the same audio and subtitles and, from Chrome, the same quality. The Player then opens the Remote. When the TV can't take over within 20 seconds, the Player goes on where it was, and says so.

The TV plays on its own: the User can close WatchClub, or lock or turn off the device they cast from. Signing out on that device stops the TV.

The first time, an iPhone asks for access to the local network, where it finds TVs. Android phones need Google Play services: without them, the cast icon doesn't show.

## The Remote

While something plays on a User's TV, or in [the Player on another device](player.md#one-screen-at-a-time), a bar shows it at the bottom of every page, in the web and the mobile apps, on all their other devices. It opens the Remote, which has:

- Play and pause, 10-second jumps, and the seek bar. While the User drags it, the picture shows the scene there
- **Up next**: the files that play after this one, as in the Player. The User can jump to any of them. Each starts at its beginning
- **Settings**: the audio, the subtitles and the quality. The mobile app picks its quality by itself, so it only has the first two
- **Watch here**, which moves the video to the device in hand, at the same second, with the same audio and subtitles
- **Stop**, which closes the Player on the other device, or the cast
- **Report a problem** with what plays, [as in the Player](player.md#controls). It goes on meanwhile

Meanwhile, Play buttons name the other device, such as "Play on Living Room" or "Play on iPhone": they play there, even when it's paused, and open the Remote. They ask which version to play, as they do for the Player. **Watch here** then moves the video.

A browser stays on the Remote until its tab closes, and a phone until it locks or shows another app. One that sleeps or loses the network leaves within 30 seconds, and comes back by itself. A browser may refuse to start a video that nobody clicked in, such as after a reload: the Remote then still shows Play. The next Episode leaves fullscreen.

On a TV, the next Episode is in the closest version to the last one, and keeps the languages of the audio and the subtitles, and the quality.

## Host it for TVs

The TV loads WatchClub from the address that the User opened it at, so that address must:

- Use HTTPS, with a certificate that TVs trust, such as Let's Encrypt's. The cast icon doesn't show without HTTPS, and a TV refuses a self-signed certificate
- Be reachable from the TV. Google's TVs often ask Google's DNS servers rather than the network's, so a name that only your router knows may not work

A reverse proxy in front of WatchClub must let WebSockets through on `/api/screen`, for casting, the Remote and what the others see on Home. Caddy and Traefik do by default. nginx needs:

```nginx
location = /api/screen {
    proxy_pass http://127.0.0.1:4000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
}
```

Without it, the Player still plays and saves where the User is.

When a TV fails, [its errors are in the server's logs](../observability.md).

## Not supported yet

- Casting from Safari, Firefox and any browser on an iPhone, where Google Cast doesn't run
- Casting from the mobile app on a TV
- The volume and fullscreen on the Remote
- AirPlay in the web Player and with the Remote: only [the Player on an iPhone](player.md#controls) offers it
