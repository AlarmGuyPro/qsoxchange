# QSOXchange chat server

The chat that QSOXchange connects to: four rooms (General, DX, HF, VHF/UHF)
where stations running QSOXchange talk, with who's online. One small program,
no database: the last 200 messages in each room are kept, in a file in its data folder,
so they're still there after a restart or an update.

A callsign belongs to the first station that signs in with it: the server gives that
station's QSOXchange a secret key, and from then on the callsign only signs in with that
key, so no one else can chat as it. New callsigns wait for you, the operator, to approve
them (see [Callsigns](#callsigns)).

## Run it

With Rust installed:

```sh
cargo build --release
QSOX_CHAT_ADDR=0.0.0.0:8080 ./target/release/qsoxchange-chat
```

Or with Docker, locked down: no writable files, no privileges, capped memory and CPU,
logs that can't fill the disk, and reachable only from the server itself (the TLS proxy
below is what the internet reaches):

```sh
docker build --pull -t qsoxchange-chat .
docker run -d --name qsoxchange-chat --restart unless-stopped \
  --read-only --cap-drop ALL --security-opt no-new-privileges \
  --memory 256m --cpus 0.5 --pids-limit 100 \
  --log-opt max-size=10m --log-opt max-file=3 \
  -v qsoxchange-chat-data:/data \
  -p 127.0.0.1:8080:8080 qsoxchange-chat
```

The `-v` volume keeps the callsign registrations and the rooms' recent messages when the
container is replaced; it's the only place the server writes.

To update (and pick up the base image's security fixes, worth doing monthly), build
again and replace the container: `docker rm -f qsoxchange-chat`, then the `run` above.

| Setting             | Default        | What it is                     |
|---------------------|----------------|--------------------------------|
| `QSOX_CHAT_ADDR`    | `0.0.0.0:8080` | Address and port to listen on  |
| `QSOX_CHAT_HISTORY` | `200`          | Messages kept in each room     |
| `QSOX_CHAT_MAX_CONNECTIONS` | `500`  | Stations connected at once; more are refused |
| `QSOX_CHAT_MAX_PER_IP` | `5`         | Connections from one address at once |
| `QSOX_CHAT_CONNECTS_PER_MINUTE` | `10` | New connections from one address in a minute |
| `QSOX_CHAT_ADMINS`  | none           | Operators' callsigns (commas between), who can approve, remove and block callsigns from their own QSOXchange |
| `QSOX_CHAT_APPROVAL` | `manual`      | `manual`: new callsigns wait for your approval. `auto`: they're in at once (still kept for the first station to claim them) |
| `QSOX_CHAT_DATA`    | `/data` (Docker), `./data` | Folder for the callsign registrations and the history |
| `QSOX_CHAT_SAVE_HISTORY` | `1`       | Keep the rooms' recent messages through restarts, in `history.json`. `0`: kept in memory only, gone when the server stops |
| `QSOX_CHAT_TRUST_PROXY` | `1`        | Take the station's address from the proxy's `X-Forwarded-For`. Set `0` if the server is ever reached without the proxy, or the header could be forged to dodge the limits |

Pass them to Docker with `-e`, e.g. `-e QSOX_CHAT_MAX_PER_IP=3`.

`GET /health` answers `ok`, for uptime checks.

### Limits

- Each message is at most 500 characters; control characters and invisible formatting
  characters (direction overrides, zero-width spaces) are removed.
- Each connection may send 5 messages in 10 seconds, and each address 8 over all its
  connections.
- Each address may have 5 connections open and make 10 in a minute: one computer can't
  fill the server, or make it send the history over and over.
- A connection that doesn't answer for 75 seconds is dropped, so a station that vanished
  gives its place back.
- Status changes and room requests (making, locking, inviting, deleting): 10 in 30 seconds
  from each connection. Each station may have 3 rooms of its own, and the chat 40 in all;
  a locked room up to 50 members.

## Rooms and private messages

Besides the four rooms everyone has, stations can make rooms of their own (from
QSOXchange 26.12.27 on): **open**, which everyone sees, or **locked**, which only the
owner and the stations they invite see. The owner can lock or unlock it, invite and
remove members, and delete it; so can an operator (`QSOX_CHAT_ADMINS`). Stations' rooms
are kept in `rooms.json` in the data folder; what's said in them is kept in
`history.json` with the rest, so you, the operator, can read a locked room's messages
there.

**Private messages** between two stations go only to the two of them, and are kept in
memory only (the last 50 between each pair), never written to disk. A station on an
older QSOXchange can't take them: the sender is told so.

Older QSOXchanges carry on as before: they see the four rooms and any open ones from
when they connected, and never see locked rooms or private messages.

## Callsigns

The first time a station signs in, its callsign is registered to it and waits for your
approval; QSOXchange shows "waiting for approval" and asks again every 30 seconds. The log
says so once, with the command to approve it:

```
pending 203.0.113.7 VK2ABC: approve with: qsoxchat approve VK2ABC
```

The admin commands run inside the container, as `docker exec qsoxchange-chat
qsoxchange-chat COMMAND`. The `qsoxchat` script in this folder shortens that; install it
once on the server:

```sh
sudo install -m 755 qsoxchat /usr/local/bin/qsoxchat
```

```sh
qsoxchat list            # every callsign, its status, when, and from where
qsoxchat approve VK2ABC  # let it chat
qsoxchat remove VK2ABC   # remove it: the next station to sign in claims it
qsoxchat block VK2ABC    # keep it out
qsoxchat help            # these commands
```

It runs `docker`, so use it as root (or as a user in the `docker` group).

- **A station on a new computer**, or one whose callsign someone else claimed first: `remove`
  the callsign, then they join from the right computer (and you approve it again).
- **A key that never arrived**: if the answer carrying the key was lost, the server gives
  the station a new one, once, when it asks again from the same address within 2 minutes and
  hasn't used the first; after that, `remove` it.
- **Before approving**, it's worth checking the callsign is real (QRZ.com) and, if you
  don't know the station, asking them by email or on the air.

### From QSOXchange

Put your callsign in `QSOX_CHAT_ADMINS` (add `-e QSOX_CHAT_ADMINS=VK2ABC` to the `docker run`,
or a line in the env file) and your QSOXchange's chat gets a **Callsigns** button: who's
waiting, approved and blocked, with Approve, Remove and Block, and a badge when someone new
asks to join. It's your registered callsign, signed in with its own key, that's trusted: no
password goes over the connection. The log notes each change (`admin VK2ABC: approve VK2XYZ`).

### Email when someone is waiting

The server can email you when a new callsign is waiting for approval: one email per
callsign, with the approve command in it, and at most 20 an hour (`QSOX_CHAT_NOTIFY_PER_HOUR`).

With Gmail, make an **app password** (your Google account needs 2-Step Verification on):
Google Account › Security › 2-Step Verification › App passwords, name it "QSOXchange chat",
and copy the 16 letters. Put the settings in a file only root can read, so the password
isn't on the command line or in your shell history:

```sh
sudo install -m 600 /dev/null /etc/qsoxchange-chat.env
sudo nano /etc/qsoxchange-chat.env
```

```
QSOX_CHAT_SMTP_USER=you@gmail.com
QSOX_CHAT_SMTP_PASSWORD=abcd efgh ijkl mnop
QSOX_CHAT_NOTIFY_TO=you@gmail.com
```

and add `--env-file /etc/qsoxchange-chat.env` to the `docker run` above. The log's first
lines then say where emails go; a failed send is logged with the reason. Other providers:
also set `QSOX_CHAT_SMTP_HOST` and `QSOX_CHAT_SMTP_PORT` (587 for STARTTLS, 465 for TLS).

The registrations are `stations.json` in the volume. Only a fingerprint (SHA-256) of each
station's key is kept, never the key itself; the key is in that station's QSOXchange
settings. A file that can't be read lets no one in, rather than anyone.

### Logs

The server logs who connects and leaves (address and callsign), connections refused and
stations slowed down for sending too much, never what's said: `docker logs qsoxchange-chat`
(add `-t` for the times). They're what to look at when someone misbehaves; the `--log-opt`
settings above keep the last 30 MB.

What's said is in `history.json` in the volume (the last 200 messages of each room, as every
station joining is shown them), saved every few seconds and when the server stops. A file
that can't be read is set aside as `history.json.damaged` and the chat starts empty.

## Put it behind HTTPS

QSOXchange connects with `wss://`, so put the server behind a proxy that
handles TLS. With [Caddy](https://caddyserver.com), which gets the certificate
itself, the whole `Caddyfile` is:

```
{
    servers {
        protocols h1 h2
    }
}

chat.example.org {
    reverse_proxy 127.0.0.1:8080
}
```

`protocols h1 h2` turns off HTTP/3, which the chat doesn't use, so Caddy doesn't
advertise or listen for it over UDP. Caddy passes the station's address on in
`X-Forwarded-For`, which the server's limits per address rely on.

Only the proxy's port (443 here) needs to be open to the internet; keep 8080 closed.

Then in QSOXchange, under Settings → Chat, turn chat on and set the server to
`wss://chat.example.org/ws`.

## Protocol

JSON text frames over a WebSocket at `/ws`.

From the station:

- `{"type":"hello","call":"VK2YI","key":"…","v":2}` first, within 10 seconds; `key` is the one the
  server gave this callsign, left out the first time; `v` 2 says it knows private messages,
  stations' rooms and statuses.
- `{"type":"say","room":"dx","text":"3B9KW 21025 CW"}`: up to 500 characters,
  at most 5 messages in 10 seconds. With `"to":"VK3IK"` (and no room) it's a private message.
- `{"type":"status","status":"away"}`: `online`, `away` or `busy`.
- `{"type":"create_room","name":"Club net","locked":true}`, `{"type":"lock_room","room":"r1","locked":false}`,
  `{"type":"invite","room":"r1","call":"VK3IK"}`, `{"type":"remove_member","room":"r1","call":"VK3IK"}`
  (yourself, to leave) and `{"type":"delete_room","room":"r1"}`.

From the server:

- `welcome`: `you` (the callsign), `rooms` (`id`, `name`, and for a station's room `owner`,
  `locked` and `members`), `history` (recent messages this station may see), `online`
  (callsigns), `presence` (each one's status), `version` (2), and `key` when this sign-in
  registered the callsign.
- `pending`: `you`, and `key` when this sign-in registered it: waiting for approval; the
  connection then closes.
- `message`: `id`, `room`, `call`, `text`, `time` (Unix milliseconds); a private one has
  `room` `@` and `to`.
- `online`: `calls`, whenever someone connects or leaves.
- `presence`: `calls`, each one's status, whenever one changes (to version 2 stations).
- `rooms`: the rooms this station can see, when they change; `room_history`: `room` and
  `history`, for a room it can newly see (it was invited to a locked one).
- `notice`: `text`, what a room request did or why it couldn't.
- `error`: `code` (`taken`, `blocked`, `full`, `unavailable`, `callsign`, `slow`, or `refused`
  for something said that couldn't go) and `text`.
