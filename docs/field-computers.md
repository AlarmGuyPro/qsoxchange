# Field computers: logging away from home and sending the contacts home

Log on a laptop at a park, a summit or a field day, then send the contacts to the computer at home that keeps your log.
Each contact comes over once, however often you send. The computer at home then does the uploads to QRZ, LoTW, eQSL and Club Log.

- The **main logger** is the computer that keeps your log, usually the one in the shack.
- A **field computer** is one you take out: a laptop now, and later a phone.

You pair each field computer with the main logger **once**. After that, sending a log home is one menu item.

## What you need

- QSOXchange on both computers. Each uses its own database: a copy of the main logger's database won't pair. On the field
  computer, start one of its own with **Log › New database…**.
- For sending over the network, both computers must be on the same network, or reach each other through a VPN such as Tailscale.
  Without a network, you can use files instead (see [No network? Use files](#no-network-use-files)).
- On the main logger, one port opened in its firewall: **7374**, TCP and UDP, for incoming connections. The field computer needs
  nothing opened.

## Setting it up

### 1. On the main logger (once)

1. Open **Settings › Other devices**.
2. Under **This is my main logger**, tick **Let my field computers pair and send here**.
3. Your firewall may ask about QSOXchange. Allow it, on **private** networks only. See [Firewall help](#firewall-help) if it
   didn't ask, or if a field computer can't connect later.
4. Note the name and the address it shows, such as `192.168.1.20`. Change the name if you like; field computers find it by that name.
   Leave the port at 7374 unless another program uses it.

Until that box is ticked, the computer opens no port at all. Once it's ticked, it stays on for that database, and it starts
again each time QSOXchange opens the database.

### 2. On each field computer (once)

1. Open **Settings › Other devices**. Under **This computer goes to the field**, give the computer a name, such as "Field laptop".
2. Press **Find my main logger**.
   - On the same network, the main logger appears by name. Press **Pair**. It's found two ways at once: a broadcast on its
     port, and by name (mDNS, the way printers are found), which works whatever port it uses. A phone or tablet does the same.
   - If nothing is found, type the main logger's address in the box and press **Pair at this address**. You'll need to do this when
     the two are on different networks (VLANs, separate Wi-Fi networks or zones, Tailscale), because Find can't see across networks.
     If the main logger uses another port, add it: `192.168.1.20:7400`.
   - A Mac may ask to let QSOXchange find devices on the local network. Allow it.
3. A 6-digit code appears on **both** screens. Check that the two codes match. Then press **Accept** on the field computer, and
   **Accept** in the window that opened on the main logger.
4. The field computer says it's paired and remembers the main logger's address. If the main logger's address changes later
   (the router gives it a new one), the field computer finds it again by name the next time it sends, and remembers the new
   address. Its key has to match, so another computer can't take its place. The main logger lists the field computer under
   **Paired field computers**.

If the codes don't match, press **Cancel** or **Refuse**: something on the network got in the way, and nothing is paired.

Once a computer is set up, the Settings tab shows only its own part. The other part is under **Use this computer as a main
logger instead** or **Use this computer in the field instead**.

## Sending a log home

On the field computer, with the log open: **Log ▾ › Send to main logger**.

- It says how many new contacts the main logger took, and how many it already had.
- If nothing is new, it says so: **Already sent: nothing new to send**.
- Send as often as you like. Only contacts the main logger doesn't have yet are added, even if you send the same log ten times.
- A change to a contact the main logger already has (a callsign corrected after sending, say) isn't sent: make it on the main
  logger too.

On the main logger:

- The first time a log arrives, it becomes a new log with the same name and setup (park, summit and so on). After that, the same
  log's contacts always go into that log.
- A window says what came in, with **Open that log**. If that log is already open, the contacts just appear in it.
- The main logger doesn't need anyone at it, only QSOXchange running with the database open and the box ticked.

## Uploads to QRZ, LoTW, eQSL and Club Log

Contacts from the field are uploaded by the **main logger**, not the field computer. When a send brings new contacts, the main
logger uploads just those to each service you've set to take contacts **as they're logged** (in Settings, where each service is
set up). Contacts already marked as sent to a service are skipped. The Q, L, E and C marks appear in the log as each upload goes
through. Uploads happen in the background, so the field computer doesn't wait for them.

If a service is set up but not "as they're logged", use that service's **Upload new contacts**, as for any log.

A field computer itself doesn't upload as you log, whatever its own Settings say: once it's paired, its contacts wait for the
main logger, so each goes up once, from one place. **Upload new contacts** still works on it, if you ever want to upload from
there; the main logger then skips the contacts already marked as sent.

## Lists kept up to date

A field computer needs some lists offline: POTA's, VKFF's and AUSParks' park lists (to name and check parks), the
country file and MASTER.SCP. The main logger, at home with the internet, keeps these up to date. Whenever a field computer talks to
its main logger (when it pairs, after each send, and each time it starts up on the same network), the two compare
when each list was downloaded, and the newer copy goes to the other, over the same sealed connection. So switching
the laptop on at home before a trip is enough to bring its lists up to date. If the field computer has newer copies
(it downloaded them somewhere with internet), they go to the main logger instead. Each send is noted in the
connection log (in the diagnostics report).

The main logger takes a list only from the field computer it paired with: each connection starts with the field
computer signing with its own key, so nothing else on the network can pass a list off as its. A list dated later than
now (a computer whose clock is wrong) counts as downloaded now, so it can't keep a newer one out. The AUSParks list built
into QSOXchange isn't shared; one downloaded (Settings › Code and park lists › Download now) or loaded from a file is.

## The DX cluster

A DX cluster lets one login per name at a time, and when a second program logs in with the same name, one of the two
is knocked off. So when a field computer pairs, if it still logs in to the cluster as your callsign, it takes your
callsign with **-1** instead (KQ4WLR-1), and the main logger keeps the plain callsign. Spots and your own spots work the
same under either name. A second field computer pairing gets -1 too; if both are on the cluster at once, the second is
told the name is in use and offered **Log in as KQ4WLR-2 here**, one click. A name you set yourself under
Settings › DX cluster is kept.

## The hand-off history

**Settings › Other devices › Hand-off history** lists every send (on a field computer) and every receive (on the main logger):

- when it happened
- whether it went over the network or by file
- the other computer
- the log
- how many contacts were new and how many were already there, or why it didn't go

**Copy as text** copies the history, for a spreadsheet or to send to someone helping you. The latest 1,000 entries are kept.

## When it doesn't connect

When pairing or sending fails, QSOXchange checks the connection step by step and says what's wrong. You can also run the check
at any time from **Settings › Other devices › Check the connection** on the field computer. It checks:

| Step | If it fails, it means… | What to do |
|---|---|---|
| This computer is on a network | No Wi-Fi or cable | Connect to the network the main logger is on, or to a VPN that reaches it |
| Find *the address* | The name can't be found | Use the main logger's number address, which its Settings › Other devices shows |
| Same network? | Only a note | On different networks, Find can't see across: type the address, and let the router pass the port |
| Connect to port 7374 (TCP): "nothing is listening" | The computer is there, but QSOXchange isn't listening | On the main logger: QSOXchange running, database open, box ticked, same port |
| Connect to port 7374 (TCP): "no answer at all" | Wrong address, the computer is off or asleep, or a firewall is dropping the port | The main logger's own firewall first (below), then any router between the networks |
| It's your main logger | Another database or computer answered | Open the right database on the main logger, or pair again |
| Find on port 7374 (UDP) | Only a note: sending works without it | Allow UDP as well as TCP if you want Find to work |

### Firewall help

The same help is in the app, with the commands filled in for your port and ready to copy.

**Windows 10 and 11**
1. The first time you tick the box, Windows asks about QSOXchange. Tick **Private networks** and press **Allow access**.
2. If you missed it: Start, type **Allow an app through Windows Firewall**, press **Change settings**, find QSOXchange and tick
   **Private**. If it isn't listed, use **Allow another app…** and choose QSOXchange.exe.
3. Your network must be **Private**, not Public: Settings › Network & internet › Wi-Fi or Ethernet › your network ›
   **Network profile type › Private**.
4. Or run this in PowerShell as administrator:
   ```
   New-NetFirewallRule -DisplayName "QSOXchange field computers (TCP)" -Direction Inbound -Protocol TCP -LocalPort 7374 -Profile Private -Action Allow
   New-NetFirewallRule -DisplayName "QSOXchange field computers (UDP)" -Direction Inbound -Protocol UDP -LocalPort 7374 -Profile Private -Action Allow
   ```
5. Norton, McAfee, Bitdefender, ESET and similar security suites replace Windows' firewall with their own. Allow QSOXchange there.

**Mac**
1. On the main logger: System Settings › Network › **Firewall**. If it's on, open **Options…** and set QSOXchange to **Allow incoming
   connections**. **Block all incoming connections** must be off.
2. On a Mac at either end: System Settings › Privacy & Security › **Local Network** › turn QSOXchange on. Without it, macOS quietly
   blocks QSOXchange from reaching other computers at home ("no route to host").

**Linux**
- ufw (Ubuntu, Mint, Debian): `sudo ufw allow 7374/tcp` and `sudo ufw allow 7374/udp`
- firewalld (Fedora, openSUSE, RHEL): `sudo firewall-cmd --permanent --add-port=7374/tcp --add-port=7374/udp`, then
  `sudo firewall-cmd --reload`
- To see that QSOXchange is listening: `ss -ltnup | grep 7374`

**Routers, VLANs, guest Wi-Fi, VPN**
- If the two computers are on different VLANs or zones, the router must allow TCP and UDP 7374 from the field computer's network
  to the main logger's address, with return traffic allowed.
- Guest Wi-Fi usually keeps devices apart on purpose. Use your main network.
- Away from home, use a VPN such as Tailscale, with the main logger's VPN address. **Don't** forward port 7374 to the internet.

**Testing by hand from the field computer**
- Windows (PowerShell): `Test-NetConnection 192.168.1.20 -Port 7374` should say `TcpTestSucceeded : True`.
- Mac or Linux: `nc -vz 192.168.1.20 7374` should say "succeeded" or "open".

### Asking for help

**About › Copy diagnostics** includes an **Other devices** section with:

- whether this is a main logger (listening, its name, port and addresses) or a field computer (what it's paired with, and where)
- the paired field computers
- the latest hand-offs

Its **connection log** lists each pairing, hand-off and upload to QRZ, LoTW, eQSL and Club Log, with what went wrong. The report
never includes any key: not the hand-off keys, public or private, and not your passwords, API keys or tokens. Anything that looks
like one, even in an error message a service sent back, is replaced with "(hidden)".

## No network? Use files

For when the two computers can't reach each other. Open **Settings › Other devices › No network? Pair and send with files
instead**. Carry the files on a USB stick, by email or in a shared folder.

- **Pair:** on the field computer, **Save a pairing file…**. On the main logger, **Open a pairing file…**.
- **Send:** on the field computer, **Log ▾ › Save a hand-off file…**. On the main logger, **Log ▾ › Take a hand-off file…**. The
  first time, choose which log the contacts go into.

A file is signed by the field computer, so a changed file is refused. A field computer paired by file can't send over the
network until it's paired over the network.

## Lost or replaced a field computer

On the main logger, press **Unpair** next to it. From then on, anything it sends is refused. What it sent before stays in your log.
To use it again, pair it again.

## Security

- Each computer has its own random key, made on that computer. A field computer's private key never leaves it.
- Pairing: the two computers swap their public keys, and both show a 6-digit code worked out from both keys, both computer IDs
  and a random number from each side. The field computer commits to its random number before it sees the main logger's, so
  nobody on the network can choose numbers to make the two codes match. They'd get one guess in a million, and both people
  still have to press Accept.
- Sending: each send makes fresh one-off keys on both sides. The main logger proves it's the computer you paired with, and the log
  is encrypted (ChaCha20-Poly1305) on the way, so nobody else on the network can read it or change it. The log inside is also
  signed by the field computer, and the main logger takes it only from a paired, not-unpaired field computer.
- The port is open only while the box is ticked, and only on the main logger.

## How it works (see `src-tauri/src/handoff.rs` and `src-tauri/src/handoff_net.rs`)

- Every contact has a record ID that's the same in every copy of it (the database's random ID and a number), so the main
  logger knows which contacts it already has. Each log has its own random ID too, so the same log always goes to the same log.
- A hand-off is an ADIF file with the log's setup, the field computer's and the log's IDs, and an Ed25519 signature in the header.
- Over the network: the main logger answers a UDP "find" broadcast on its port, announces itself by mDNS (`_qsoxchange._tcp`,
  with its name, port and database ID; UDP 5353, which most firewalls allow on a private network), and takes WebSocket connections on the same port
  (TCP). Pairing is as above. A send is a "hello" with one-off X25519 keys (the main logger signs both with its own key), then the
  hand-off and the answer sealed with a key from both.
- The history is kept in each database (`handoff_history`), the latest 1,000 entries.
