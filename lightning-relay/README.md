# QSOXchange lightning relay

The storm watch's lightning near you: Blitzortung.org's strikes near a station. Blitzortung's terms ask that apps
don't fetch its data from its own servers, so QSOXchange asks this small relay instead. It takes in the feed
Blitzortung gives approved projects, keeps only the last 15 minutes of strikes in memory, and answers one question:
which strikes are within N km of this point.

There's no bulk download (at most 500 strikes, within 100 km of one point, the nearest first) and a limit on how
often one address may ask, so the data can't be scraped or served again from here. It writes nothing to disk.

The data is Blitzortung.org's and its contributors', under CC BY-SA 4.0. QSOXchange credits it wherever a lightning
warning is shown.

**It's not in use yet.** QSOXchange's lightning warning is switched off until Blitzortung.org agrees to the project
(`STRIKES_ALLOWED` in `src-tauri/src/strikes.rs`, `LIGHTNING_ALLOWED` in `src/lib/lightning.ts`). Once it does, it
gives the feed's address, and the release build is given this relay's address as the `QSOX_STRIKES_URL` secret
(`https://chat.example.org/strikes-xxxxxxxxxx`), so it's compiled into the app but never written in the source.

## Run it

Beside the chat server, on the same machine and behind the same proxy, the same way:

```sh
docker build --pull -t qsoxchange-lightning .
docker run -d --name qsoxchange-lightning --restart unless-stopped \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 256m --cpus 0.5 --pids-limit 100 \
  --log-opt max-size=10m --log-opt max-file=3 \
  -e QSOX_STRIKES_FEED=wss://the-address-blitzortung-gives \
  -p 127.0.0.1:8081:8081 qsoxchange-lightning
```

There's no volume: nothing is kept but the last 15 minutes, in memory.

| Setting | Default | What it is |
|---|---|---|
| `QSOX_STRIKES_ADDR` | `0.0.0.0:8081` | Address and port to listen on |
| `QSOX_STRIKES_FEED` | none | The feed's address (`ws://` or `wss://`), as Blitzortung gives it. Without it nothing comes in, and every answer is empty |
| `QSOX_STRIKES_FEED_HELLO` | none | A message to send when the feed connects, if it asks for one |
| `QSOX_STRIKES_PER_MINUTE` | `20` | Questions from one address in a minute (QSOXchange asks every 3 minutes) |
| `QSOX_STRIKES_PER_SECOND` | `50` | Questions from everyone together in a second, so many addresses at once (a botnet) can't keep it busy. Each question looks only at the strikes in a box around its point |
| `QSOX_STRIKES_TRUST_PROXY` | `1` | Take the asker's address from the proxy's `X-Forwarded-For`. Set `0` if it's reached without the proxy |
| `QSOX_STRIKES_PATH` | `/strikes` | The path strikes are asked at. One hard to guess (`/strikes-` and ten random letters and digits) keeps casual probing away while staying on 443, so it still works on networks that allow only the usual web ports. Letters, digits, `-` and `_` only |

The feed's messages are read as JSON: a strike `{"time", "lat", "lon"}`, or a list of them, the time in Unix seconds,
milliseconds or nanoseconds. Anything else is passed over. If the feed Blitzortung gives is shaped otherwise,
`read_feed` in `src/main.rs` is the one place to change. When the feed drops, it connects again, waiting longer each
time, up to a minute.

`GET /health` answers `ok: <n> strikes kept, feed connected` (or `not connected`), for uptime checks.

## Behind HTTPS

In the chat server's `Caddyfile`, the relay goes in the same site, under `/strikes`:

With `QSOX_STRIKES_PATH` set, use the same path here (`/strikes-xxxxxxxxxx*`):

```
chat.example.org {
    handle /strikes* {
        reverse_proxy 127.0.0.1:8081
    }
    handle {
        reverse_proxy 127.0.0.1:8080
    }
}
```

Keep 8081 closed to the internet, as 8080 is.

## Asking it

`GET /strikes?lat=-34.93&lon=138.60&radius=30` (or your `QSOX_STRIKES_PATH`): the strikes within 30 km (1 to 100; 30 if left out) in the last 15
minutes, the nearest first, as `[{"time": 1798600000000, "lat": -35.02, "lon": 138.51}, …]` (time in ms).
