# Privacy Policy

Last updated: {{c:updated}}

This policy explains which personal data the magnup.com website, the official Magnup server
(chat.magnup.com), the web app (app.magnup.com) and the notification gateway (push.magnup.com)
process, why, and for how long, under Turkish Personal Data Protection Law No. 6698 (KVKK).

## Data controller

- **Name:** {{c:legal_name}} ("{{c:trade_name}}")
- **Address:** {{c:address}}
- **MERSIS:** {{c:mersis}}
- **KEP:** {{c:kep}}
- **E-mail:** {{c:email_privacy}}

## Which server, whose responsibility?

Anyone can run a Magnup server. **This policy applies only to the official services above.** When
you use another Magnup server, the person or organisation running it is responsible for your data;
check that server's rules and privacy policy. Magnec has no access to data on those servers.

## What we process

**On the official server (chat.magnup.com):**

- **Account:** username, e-mail address, a one-way hash of your password (argon2id; the password
  itself is never stored), when the account was created.
- **Profile:** display name, about text, avatar, status message; only if you add them.
- **Content:** messages in channels and private conversations, uploaded files, reactions, read
  state, polls, events and your answers, forum posts.
- **Sessions:** the names of the devices you signed in with, when they were last seen and the IP
  address each session was last used from. Session keys are stored only as hashes.
- **Security:** if you turn on two-step sign-in, its key and hashes of your recovery codes; if you add
  a passkey, its public key (your fingerprint or face never reaches the server); the audit log of
  administrators' actions; reports you send.
- **Voice and video rooms, calls:** audio and video are relayed live and **never recorded**. A record
  of each one-to-one call (who called, when, how long) is written as a note into the two people's
  private conversation.
- **Notifications:** the notification address of your phone or Windows computer (a Google FCM token,
  a UnifiedPush address or a Windows notification channel) and the numbers of messages waiting to be
  notified. They stay queued for at most 24 hours.
- **Games:** the result, players, duration and rating change of finished games; a replay record (the
  moves and the board as a spectator sees it; hidden hands only the winner's, once the game is over);
  your rating and statistics per game. Table chat stays in memory only while the table is open and is
  never stored.
- **End-to-end encryption:** if you turn encryption on, your public keys, a copy of your private key
  locked with your recovery passphrase and (if you turn it on) your encrypted history backup. The
  server never sees the passphrase and cannot open the copy or the backup. In encrypted private
  channels, the channel keys sent to members' devices wait on the server, encrypted, until the device
  picks them up; the server cannot open them.
- **Saved messages and channel preferences:** the numbers of the messages you save (not a copy of the
  message; encrypted messages are never sent) and the channels you hide are stored on the server so
  every device of yours shows the same.
- **Yakındakiler (nearby):** a 30-day certificate the server issues for your device's nearby key, for
  messaging without internet. Messages sent without internet travel between phones.
- **Profile picture on IRC:** with "Share on IRC networks" on, your picture is stored on the official
  server and only a short id is shared on IRC.
- **Server directory and community catalog:** the official server also keeps the list of public Magnup
  servers and the bot catalog. A listed server's name, address, description and member counts, and the
  details of a bot submitted to the catalog, are public. The IP address of whoever reports a server or
  submits a bot is stored with the record to prevent abuse.
- **Support centre:** where a business has opened a support workspace, its customers' names, e-mail
  addresses, phone numbers, conversations, files they send and ratings are kept in it and seen by its
  members only. The business chooses for how long, and can download or delete a customer's data. If
  the business has turned the AI assistant on, conversations are sent to the AI service it chose. The
  business is the controller of this data.
- **Bridges:** where the server has them on and you connect an account of yours, its session
  (encrypted) and the latest messages of its chats are kept; disconnecting deletes them.
- **Technical logs:** the server's error and operation logs. To prevent abuse, login attempts are
  counted per IP address briefly in memory and never written to disk.

**On magnup.com:** no cookies, no analytics or advertising tools. The web server keeps no visitor
log. Only your language choice is kept in your browser. The status page checks the official services
from your browser; the download section reads the list of downloads.

**On the notification gateway (push.magnup.com):** it passes the wake-up signals Magnup servers send
to phones and Windows computers on to Google and Microsoft. It stores nothing; notification addresses
are kept in memory briefly, for rate limiting only.

## Encryption

Connections are always encrypted: chat and files with TLS 1.3, voice and video with DTLS-SRTP. When
both people have turned end-to-end encryption on, **the text, files, images and voice messages of
private chats** are encrypted on the sender's device and cannot be read by the server
([details](/encryption)). In private channels the channel manager can turn on end-to-end encryption; that channel's messages and
files are then protected the same way. **Not end-to-end encrypted:** messages in public channels and
in channels without encryption, reactions, read receipts, who wrote to whom and when, channel
membership, and voice and video calls (the server relays them without recording). During a call the
connection quality (delay, loss) is measured only to show it and is not stored.
These are processed on the server without end-to-end encryption; its operators can technically
access them.

## Why, and on what legal ground?

| Purpose | Legal ground (KVKK art. 5) |
|---|---|
| Creating and verifying your account, signing you in | Performance of a contract |
| Delivering and storing your messages, files and calls | Performance of a contract |
| Sending notifications | Performance of a contract; you can turn notifications off in the app |
| Keeping the service secure, preventing abuse and attacks | Legitimate interest |
| Handling reports, removing content that breaks the rules | Legitimate interest |
| Meeting lawful requests from authorities | Legal obligation |

Your data is **never sold, and never used for advertising or profiling.** The apps send no usage data
(telemetry).

## Who receives it

To run the service we rely on:

- **Hosting:** the official server and the website run in the data centre of {{c:hosting_en}}. Data is
  stored there.
- **E-mail:** verification and password reset e-mails are delivered to your mail provider (e.g. Gmail,
  Outlook).
- **Google Firebase Cloud Messaging:** for notifications on Android phones with Google services.
- **Microsoft Windows Push Notification Service (WNS):** for notifications in the Windows app.
- **UnifiedPush distributor:** on phones without Google, the distributor you chose (e.g. ntfy).
- **Let's Encrypt:** for the TLS certificate; it only sees the domain name.

Message notifications **carry no content**: Google, Microsoft or the distributor only receive the
notification address and a "wake up" signal, never the message, its sender or its channel. The app
fetches the message from the server directly. An **incoming call** notification, so that it can ring
while the app is closed, carries the caller's username and display name, the server's address and
whether it is a voice or video call.

**Transfers abroad:** hosting is in Germany and the notification services belong to US-based
companies. These transfers are made in line with the conditions of KVKK art. 9. You can turn
notifications off in the app's settings; then nothing goes to a notification service.

## How long

- **Account and content:** until you delete your account. If the server owner set a retention period
  for channels (30 days, 90 days, 1 year), messages are deleted when it ends. Disappearing messages
  are deleted with their files when their time is up.
- **Deleting your account:** in the app, *My account → Delete your account*. It is removed after 7
  days; logging in before then cancels it. Your channel messages are deleted if you choose, otherwise
  kept under the name "Deleted user".
- **Deleted messages:** the content is removed immediately.
- **Pending notifications:** at most 24 hours.
- **Audit log:** 90 days.
- **Database backups:** taken nightly and kept for 14 days; deleted data leaves the backups by the end
  of that period at the latest.
- Statutory retention obligations remain reserved.

## Apps

The desktop, Windows, Android and browser apps send no usage data. The app connects to IRC networks
directly; IRC history is stored only on your device, encrypted (AES-256-GCM) when a keyring is
available. Passwords, session keys and your encryption key are kept in the operating system's keyring,
or in the app's own storage where there is none (e.g. in the browser). Radio is streamed directly from
the station, which sees your IP address. Previews of image links and YouTube cards in messages are
fetched by the app straight from that site, which sees your IP address (previews can be turned off in
the settings). Community games and bots are services of other developers; their terms apply.

## Your rights

Under KVKK art. 11 you may learn whether your data is processed and request information about it,
learn the purpose of the processing and whether it is used accordingly, know the third parties it is
transferred to, ask for incomplete or wrong data to be corrected and for data to be deleted or
destroyed, ask for these actions to be notified to those it was transferred to, object to a result
reached solely by automated analysis, and claim compensation for damage.

You can exercise many of them yourself in the app:

- **A copy of your data:** *My account → Download my data* (your profile, messages, private
  conversations and files in one ZIP file).
- **Correction:** you can change your profile in the app; write to us for anything else.
- **Deletion:** *My account → Delete your account*.

For other requests write to {{c:email_privacy}} from your account's e-mail address, or apply in
writing to {{c:address}} or to the KEP address {{c:kep}}. Your request is answered free of charge
within 30 days at the latest. If you are not satisfied with the answer you may complain to the Turkish
Personal Data Protection Board.

## Children

The official server is not for children under 13. If you are under 18, get a parent's or guardian's
consent before creating an account.

## Changes

If we change this policy we publish the new version on this page and announce important changes on the
official server.
