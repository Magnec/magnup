# Self-hosting guide

Everything you need to set up, run and update your own Magnup server. One command to install; the rest
happens in the browser.

## What you need

- **A virtual server:** Debian 12/13 or Ubuntu 22.04/24.04, amd64. For a small community 2 GB of RAM is
  plenty; a server for a few euros a month is enough.
- **A domain name:** an A record pointing at the server's IP address (e.g. `chat.example.com`).
- **Open ports:** TCP 22, 80, 443; UDP and TCP 50000 for voice and video; UDP and TCP 3478 for TURN. The
  installer opens the server's own firewall. If your hosting provider has a separate firewall in its
  panel, open them there too.

## Installing

As root on the server:

```bash
curl -fsSL https://magnup.com/install | sh
```

The script downloads the program, sets up the service and the nightly backup, and opens the firewall. At
the end it prints an address like this:

```
http://SERVER_IP/setup#KEY
```

Open it in your browser and follow the steps:

1. **Server name.**
2. **Domain:** the screen shows the A record to add and checks that it has arrived. The certificate is
   obtained automatically and the server switches itself to HTTPS.
3. **Admin account:** becomes the server's owner.
4. **E-mail:** sent directly from this server, through Postfix, through an external service, or no
   e-mail for now (see below).
5. **Sign-up rule:** invitation only, open or closed; and the channels newcomers join.

The key in the address works once; someone who opens it before you cannot take over the server. If you
lose it, `cat /var/lib/magnupd/setup-token` on the server shows it.

After setup the server also serves the web app at its own address: opening `https://YOUR_DOMAIN/` in a
browser opens the app.

## Admin dashboard

At `https://YOUR_DOMAIN/dashboard`, where the owner and admins sign in with their own accounts:

- **Overview:** numbers of users, channels and messages, charts, warnings.
- **Users:** search, roles, suspensions, approving accounts with unverified e-mail, sending a password
  reset code.
- **Invites:** invite codes and a ready-made message to share.
- **Roles, Reports, Audit log, Security:** custom roles and permissions, incoming reports, every action
  admins take, requiring two-step sign-in for admins.
- **Brand:** the server's logo, banner, colour and welcome text.
- **Games, Store, Lua scripts:** turning games on and off, ready-made bots, small scripts that run inside
  the server ([Lua guide](/en/lua)).
- **Discovery:** listing your server in the public [server list](/en/servers).
- **Backups** and **System.**

## E-mail

Magnup sends new accounts a verification code and forgotten passwords a reset code. Codes are valid for
30 minutes.

| Method | When |
|---|---|
| From this server | If port 25 is open. Nothing else to install; Magnup signs the mail (DKIM) and delivers it itself. |
| Postfix | If port 25 is open and you want a queue. Choosing it in the dashboard installs Postfix. |
| External service | If port 25 is closed (many cloud providers close it): Brevo, Zoho or your host's SMTP. |
| No e-mail | Approve accounts in the dashboard, or turn e-mail verification off. |

With the first two methods, add the **SPF, DKIM and DMARC** records the dashboard shows to your DNS, and
set **reverse DNS** to your domain in your hosting provider's panel, so mail doesn't land in spam. The
dashboard checks each record live and can send a test e-mail.

If the receiving server turns the first e-mail away for now (greylisting), Magnup retries by itself after
1, 3, 6 and 10 minutes. Each failed attempt is written to the server log with its reason.

## Phone and Windows notifications

For notifications while the app is closed, your server sends wake-up signals to Magnup's gateway
(`https://push.magnup.com`), which passes them on to Google (Android) and Microsoft (Windows). In the
dashboard: **Settings → Phone notifications**. The signals carry no message content. If you leave it
empty, only phones that use UnifiedPush get notifications.

## Support centre and bridges

New in 5.0, both installed turned off. Turn them on in the dashboard: **Support → Turn Support on**; bridges
are in **Settings** on the same page. Or in the file `/etc/magnupd/magnupd.toml`:

```toml
[support]
enabled = true          # writing with customers: site chat, e-mail, Telegram, WhatsApp Business…

[bridges]
networks = ["telegram", "matrix", "slack", "discord"]   # people's own accounts, and paired channels
```

Then `systemctl restart magnupd magnup-omni`. A choice made in the dashboard takes the place of the file's. With support on, **Support** appears in the
administrator's sidebar in the app, where the first workspace is made. The Telegram bridge also needs
`telegram_api_id` and `telegram_api_hash` from [my.telegram.org](https://my.telegram.org). WhatsApp
forbids bridging a personal account (`"whatsapp"`); the number can be banned.

## Updating

Run the same command again; settings and data are kept, and the database is upgraded by itself when
needed:

```bash
curl -fsSL https://magnup.com/install | sh
```

Release notes are in the [changelog](/en/changelog). To back up by hand before updating, use **Backups →
Back up now** in the dashboard.

## Backups

The installer backs up the database to `/var/backups/magnupd/` every night and keeps 14 days of backups.
Uploaded files are in `/var/lib/magnupd/files/`. Copy the backups to another machine too, in case
something happens to the server:

```bash
rsync -a root@SERVER_IP:/var/backups/magnupd/ ~/magnup-backup/db/
rsync -a root@SERVER_IP:/var/lib/magnupd/files/ ~/magnup-backup/files/
# With the support centre on: customers' files and the key of the channels' secrets
rsync -a root@SERVER_IP:/var/lib/magnupd/support-files/ ~/magnup-backup/support-files/
rsync -a root@SERVER_IP:/var/lib/magnupd/support.key ~/magnup-backup/
```

## Files

| Path | What |
|---|---|
| `/etc/magnupd/magnupd.toml` | Start-up settings (ports). Everything else is in the database. |
| `/var/lib/magnupd/magnupd.db` | Database |
| `/var/lib/magnupd/files/`, `avatars/` | Uploaded files and avatars |
| `/var/lib/magnupd/acme/` | Certificates |
| `/var/lib/magnupd/dkim.pem` | E-mail signing key |
| `/var/backups/magnupd/` | Nightly backups (14 days) |

## Command line

```bash
journalctl -u magnupd -f        # live log
C="--config /etc/magnupd/magnupd.toml"
runuser -u magnupd -- magnupd $C setup-url                  # setup / dashboard address
runuser -u magnupd -- magnupd $C invite create --uses 5
runuser -u magnupd -- magnupd $C user set-role alice admin  # owner | admin | moderator | member
runuser -u magnupd -- magnupd $C user reset-password alice
```

## Behind a reverse proxy

If other sites run on the same machine, you can run Magnup behind Caddy or nginx.
`/etc/magnupd/magnupd.toml`:

```toml
data_dir = "/var/lib/magnupd"
public_url = "https://chat.example.com"
[http]
listen = "127.0.0.1:8080"
[tls]
mode = "proxy"
```

For Caddy: `chat.example.com { reverse_proxy 127.0.0.1:8080 }`. Ports 50000 for voice and video and 3478
for TURN (UDP and TCP) must still be open directly.

## Source code obligation

Magnup is licensed under the AGPL-3.0. The server shows a "Source code" link in the dashboard and the apps
(by default: [GitHub]({{c:github}})). If you run a **modified** `magnupd`, put the address of your own
source at the top of the configuration: `source_url = "https://example.com/source"`. Details are on the
[license](/en/license) page.

## Troubleshooting

- **No certificate:** check that the A record points at the server's IP and ports 80/443 are open
  (including your hosting provider's firewall).
- **Voice or video won't connect:** make sure ports 50000 and 3478 (UDP and TCP) are open.
- **E-mail doesn't go out:** see the checks in the dashboard's **E-mail** section and the
  `journalctl -u magnupd` log. If port 25 is closed, choose an external service.
- **Forgot the dashboard address:** `runuser -u magnupd -- magnupd --config /etc/magnupd/magnupd.toml setup-url`.
- For anything you can't solve, open an issue on [GitHub]({{c:github}}/issues).
