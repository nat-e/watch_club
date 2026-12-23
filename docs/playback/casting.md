# Casting to a TV

Users cast what they watch to a Chromecast, or to a TV with Google Cast, then control it with the Remote from any of their devices.

## Cast

The Player shows the cast icon in Chrome, on a computer or an Android phone. The User picks a TV, which goes on from the same position, with the same audio, subtitles and quality. The Player then opens the Remote. When the TV can't take over within 20 seconds, the Player goes on where it was, and says so.

The TV plays on its own: the User can close WatchClub or turn off the device they cast from. Signing out on that device stops the TV.

## The Remote

While something plays on their TV, a bar shows it at the bottom of every page, on all the User's browsers, on iPhones and iPads too. It opens the Remote, which has:

- Play and pause, 10-second jumps, and the seek bar
- **Up next**: the files that play after this one, as in the Player. The User can jump to any of them
- **Settings**: the audio, the subtitles and the quality
- **Stop casting**

Play buttons become "Play on TV", and play there. The next Episode keeps the languages of the audio and the subtitles, and the quality.

## Host it for TVs

The TV loads WatchClub from the address that the User opened it at, so that address must:

- Use HTTPS, with a certificate that TVs trust, such as Let's Encrypt's. The cast icon doesn't show without HTTPS, and a TV refuses a self-signed certificate
- Be reachable from the TV. Google's TVs often ask Google's DNS servers rather than the network's, so a name that only your router knows may not work

A reverse proxy in front of WatchClub must let WebSockets through on `/api/tv`. Caddy and Traefik do by default. nginx needs:

```nginx
location /api/tv {
    proxy_pass http://127.0.0.1:4000;
    proxy_http_version 1.1;
    proxy_set_header Upgrade $http_upgrade;
    proxy_set_header Connection "upgrade";
}
```

When a TV fails, [its errors are in the server's logs](../observability.md).

## Not supported yet

- Casting from the mobile app, and its Remote. What a User plays in the app while something plays on their TV plays on the TV
- Casting from Safari, Firefox and any browser on an iPhone, where Google Cast doesn't run
- AirPlay, and the TV's volume
