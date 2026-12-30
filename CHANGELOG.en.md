# Changelog

Magnup releases: the app (Linux, Windows, Android, web), the server (`magnupd`) and the protocol (`magnup/1`).
On the web: [magnup.com/en/changelog](https://magnup.com/en/changelog) · Türkçe: [CHANGELOG.md](CHANGELOG.md)

Each release lists the highlights first, then the details.

## 5.4.0 — 2026-12-30

- **A new admin panel:** nine sections instead of a long menu, with each section's pages as tabs. Any setting, page or person is found with `Ctrl+K`. The overview compares with the period before and shows what is happening on the server now and what needs your attention. Light and dark themes, the phone layout and readability were redone.
- **Guests see what they have walked into:** a guest now has a home page with the channels, rooms and tables open to them, upcoming events, and the channels that open with an account. The panel has three ready-made levels (Narrow, Balanced, Wide) or single switches, with a live preview of what a guest sees. Channels you choose can be read by every guest. Private channels are never named; the names of members online show only if you turn that on.
- **Microphone permission (Android):** when the permission was taken back, or given for one time only, the microphone button asks for it again.
- **Two devices:** when you enter a room from another device, the earlier one says so and leaves; it used to stay in the room, silent.
- **Fixed:** the "Go" buttons of the panel's alerts did not open their page.
- Note for updates: where guests are already in use, the new permissions start turned off.

## 5.3.2 — 2026-12-30

- **Android notifications through Google:** on phones with Google services, message and call notifications arrive while Magnup is closed, with no extra app to install. A notification carries no message content: the phone wakes up and fetches the message from its own server. People who run their own server use the same gateway (`push.magnup.com`); it can be turned off in the panel.
- **Fix:** in light themes the buttons of the call screen (microphone, camera, screen, more) could not be seen on the dark call area. They are white in every theme now.

## 5.3.1 — 2026-12-28

- **Fixed (Android): the microphone did not work on a newly installed phone.** The first call connected while Android's microphone question was still on screen; the audio engine tried to start without the permission and stayed silent until the app was closed. The permission is now asked for, and answered, before the call.
- After the first login the microphone permission is asked for once, so the first call does not wait.
- If it is refused, an incoming call is not lost: the app says how to allow it, with an **Open settings** button, and the call can be answered once it is allowed.
- For a call that connected while the app was in the background, the microphone service is renewed when you return to the app.

## 5.3.0 — 2026-12-27

- **A link to a game table:** anyone sitting at a table can **share its link**, before or during the game. Someone with an account sits down at once; if the game is on they take a computer's place, and if no seat is free they watch. Someone without an account sees who calls them, then logs in or signs up and sits; if the host allowed it, they just write a name and sit as a guest. A link written in a chat opens inside the app.
- **VIP (+):** those who manage a channel can give someone the VIP mark (member menu, `/vip name` or `/voice name`). VIPs are listed under the managers and above everyone else online, with a + next to their name. The mark gives no permissions.
- **New e-mails:** codes, invitations and account mails are now designed. There are three designs: Curious mascot, Night and Chat. An administrator sees the real mail at desktop and phone width in the panel and picks one. Pictures are inside the mail and reading is not tracked.
- **Editing people from the panel:** username, display name, about, e-mail and profile picture. Only the server owner changes e-mail addresses. The person is told when their name or address changes, and every change is in the audit log. The username of someone who uses end-to-end encryption cannot be changed, as their earlier encrypted messages are tied to it.
- **Fixed:** someone else's game history could show the name of a channel you cannot see.

## 5.2.0 — 2026-12-27

- **Guests:** someone without an account types a name in a browser and sees only the place opened to them: a channel, a voice room or a game table. Three ways in: an **invitation** for one person (also by e-mail), a **link** several people can use, and a **"Come in as a guest"** button on the login screen. Off by default; turned on from the panel's Guests page ([docs/MISAFIR.md](docs/MISAFIR.md), Turkish; protocol: PROTOCOL §43).
- The panel decides what guests may do: write, speak, camera, screen, files, links, play, watch, open tables, older messages. Separately for those who were called in and those who used the button.
- Whoever called them, or a moderator, sees guests at the door and lets them in or turns them down, and can remove or ban them later. The panel has "close the entrance and remove everyone".
- A **Guest** mark stands next to a guest's name everywhere, and the channel's header says a guest is there. Guests do not see what was written before them, other channels or the member list; no setting opens private messages or encrypted channels to them.
- Guests can be called to a game table; such a table is played without points. A guest who creates an account keeps what they wrote.
- **Fixed:** members without the camera or screen sharing permission could not enter a voice room. They now can, and talk; they just do not see the button they may not use.
- **Fixed:** opening and closing tables at the same moment could, very rarely, lock up the server's games.
- On phones, the button in the list of game tables no longer squeezes the names.

## 5.1.1 — 2026-12-27

- **Screen sharing no longer freezes:** a screen where nothing moves sends little; the server took that for a slow link on the viewer's side, and paused the share for seconds when something changed. It now pauses only on a link that is really full. A single packet lost on the way could also freeze the screen for long, sometimes for good; it is now waited for one second at most. On a clean network the longest freeze went from 8–10 seconds to about 2. Coming back from another tab shows the picture in 2 seconds instead of 9, and the quality no longer goes back and forth.
- The message box's bold, italic and link buttons are on the left again, in line with the text.

## 5.1.0 — 2026-12-26

- **Ask the team from Support:** without leaving the conversation an agent asks in a chat channel ("do we have this one?"), with the customer's photo if they like; answers given there, photos included, come back to the conversation as private notes. The customer's name and number are not sent to the channel, and the customer never sees the notes. An answer edited or deleted in the channel changes in the note too. End-to-end encrypted channels cannot be used.
- **Bots and webhooks are renamed on the panel:** username and display name; the token or address stays, and past messages show the new name.
- A guide with a tested sample for showing a shop's orders in Support: [docs/SIPARIS-ENTEGRASYONU.md](docs/SIPARIS-ENTEGRASYONU.md) (in Turkish).

## 5.0.1 — 2026-12-26

- **The support centre and bridges are turned on and off in the panel:** the Support page of the admin panel, also for who may open workspaces, which bridges are on and the Telegram bridge's key. Only the server's owner changes them; the server restarts for a few seconds. What is chosen there takes the place of `magnupd.toml`. Turning off deletes nothing.
- The update script no longer stops halfway on a server with no backup under the old name.

## 5.0 — 2026-12-26

- Foundation of the support centre (omnichannel, karar 0062): workspaces, membership by invitation, roles, teams, channel inboxes, contacts, conversations, internal notes, audit log. Off by default (`[support] enabled`). Details: docs/OMNICHANNEL.md, PROTOCOL §41.
- **Support** page in the app: conversation list (Mine / Unassigned / All), replies and private notes, canned replies with `/`, assignment, status, snoozing, priority, labels, customer card, invitations, unread badge and notifications.
- Support notifications also reach phones and closed tabs (the assignee; with nobody assigned, agents who are not away); a tap opens the conversation.
- Sealed channel secrets for Telegram and e-mail inboxes, and the internal API for the `magnup-omni` service, local-only and token-protected (docs/OMNI-IC-PROTOKOL.md); replies show their delivery live.
- **Telegram channel:** the new `magnup-omni` service (in the server package); a Telegram bot is added from the manage window, customers who write to it appear in Support and replies go back through it.
- **Site widget:** a chat button added to a website with one line of code; visitors write without an account and get replies at once; it works only from allowed sites, and visitors never see notes or agents' usernames.
- **E-mail channel:** mail to an address becomes conversations and replies go back in the same thread; auto-replies and mailing lists are left out; TLS only, and only mail servers on public addresses.
- **WhatsApp Business, Messenger and Instagram channels:** Meta's webhooks are taken with their signature checked, replies go out through Meta, WhatsApp's read receipts show; a closed 24-hour window is explained to the agent, who can then pick an approved template.
- **Business hours and SLA:** an automatic reply to customers who write out of hours (once in 12 hours); first response, next response and resolution deadlines (optionally counting business hours only); conversations close to their deadline show orange, overdue ones red, and the assignee is told.
- **Teams and automation rules:** teams are managed in the app; "When / If / Then" rules send conversations to a team, label them, set their priority, answer with a canned reply or assign them to the least busy available agent; each rule's last runs can be seen. Rules never trigger each other and run at most 3 times an hour on one conversation.
- **Satisfaction survey:** when an answered conversation is resolved, the customer is asked once, on the same channel, for 1 to 5 and a comment (buttons in the widget, elsewhere a link or a lone digit reply); the rating shows in the conversation and the list.
- **Reports:** conversation volume, first reply and resolution times, SLA compliance, satisfaction; a daily chart, a weekday × hour heatmap, breakdowns by agent, team, channel and label; date, channel, team and agent filters; CSV download (without customer details).
- **Support screens redesigned:** managing a workspace is now a full page with a menu (on phones too), conversations and customer details read better, the list and the conversation sit side by side on a laptop as well, and unsaved changes warn before you leave.
- **Every screen gone over** ([docs/ARAYUZ-DENETIMI.md](docs/ARAYUZ-DENETIMI.md) §5, Turkish): the brownish tones that did not match the theme are gone from selected rows, checkboxes and chips; on phones the header of an encrypted channel no longer breaks into three lines and the open settings section stays in view; the add-server, poll, bulk-delete, radio, notifications and profile windows are laid out properly.
- **Calls and game tables** fit every screen: a call fills the screen when the phone is turned on its side; "Leave" no longer runs off the edge in voice rooms on phones; "Rematch" after a game and "Continue" after a hand show on a phone on its side too; pişti, dice, okey, 101, chess and the quiz sit properly on small screens. Capitalised Turkish headings use "İ".
- **Easier first steps in Support:** a workspace without a channel leads to adding the first one; a new site widget shows its code right away, and its name, sites, greeting, colour, corner and "by Magnup" can be changed later. A new conversation nobody has taken is announced by a strip and a badge even while you look at "Mine", and **Take it** takes it; tapping a notification opens that conversation.
- **Support API and webhooks** ([docs/DESTEK-API.en.md](docs/DESTEK-API.en.md)): a workspace connects to its own systems. Signed webhooks (with retries, only to public https addresses, without private notes), API keys shown once (read only or read and write, with an end date), and your own app as a channel. Automation rules can call a webhook and send e-mail (to members only).
- **An assistant in Support:** a business connects the OpenAI-compatible service of its choice with its own key. Agents get suggested replies, summaries, corrections, a warmer or shorter wording and translation; rules can sort with it. E-mail addresses and long numbers are removed before sending, private notes are never sent.
- **An answering bot (optional, off by default):** answers only from the business's articles, says it is automatic, and hands over to a person when it is not sure or the customer asks.
- What is being written in Support now belongs to its conversation: an unfinished text stays there when another one is opened.
- **Calls from the site:** an agent calls a visitor on the site, by voice or video, without an account; visitors can ask for a call from the chat bubble. Turned on in the channel's settings; the visitor sees neither the agent's username nor address.
- **Installation:** `install.sh` now also sets up the `magnup-omni` service, the WhatsApp helper `magnup-wa-bridge` and the token they share; the `[support]` and `[bridges]` sections are added to `magnupd.toml` turned off. The programs carry no folder paths of the machine that built them, and the Linux app loads libraries from its own folder only.
- **Bridges** ([docs/KOPRULER.md](docs/KOPRULER.md)): where the server's owner turns them on, people connect their own Telegram, Matrix, Slack (and, accepting the risk, WhatsApp) accounts and read and answer their chats from Magnup; only they see them. Channel managers pair a channel with a Discord or Slack channel through their own bot: each side sees the other under their names, edits and deletions included. Off by default; an encrypted channel cannot be paired.
- **Photos and files** on every channel, both ways: what a customer sends shows in the conversation, agents attach files to replies (25 MB at most; 10 MB from the site widget). Programs are refused; files open only through signed addresses that run out, and go with their conversation.
- **Search and filters:** find conversations by words, customer or `#number`; filter by channel, team, label, priority and notes that mention you; keep a filter as a **view** and open it in one tap.
- **Customers page:** search, details, earlier conversations, editing, blocking, merging two records of the same person, downloading all their data, and deleting for good.
- **Working as a team:** see who is writing; if a colleague has answered meanwhile you are asked before yours goes out; mention people with `@name` in notes; see when the customer is typing and has read; act on many conversations at once; keyboard shortcuts (`?` lists them); your own status (Available, Busy, Away) and notification choices.
- **Macros, custom fields, filled-in texts:** several steps in one tap; your own fields on customers and conversations (text, number, date, list, yes/no); `{{contact.name|dear customer}}` in canned replies.
- **Rules:** a "the customer has waited this many minutes" trigger and conditions on custom fields. Open conversations of whoever goes away can go back to the team.
- **Site widget:** a name and e-mail form before writing (optional or required), search in the help topics you publish, "We usually reply within 10 min", a logo; customers signed in on your site are known through a signed identity ([docs/DESTEK-API.en.md](docs/DESTEK-API.en.md) §3).
- **Channel access and privacy:** only the people and teams you choose see a channel; resolved conversations are deleted by themselves after the time you set.
- **For the server's owner:** a Support page in the admin panel with each workspace's usage, limits (`[support.quota]`) and a pause.
- Small windows that ask for a name (a team's name, a reason for a kick) raised an error behind the scenes while closing; fixed.

## 4.2.3 — 2026-12-24

- **Call audio tested on real Android** ([docs/SES-SORUNU-4-2-3.md](docs/SES-SORUNU-4-2-3.md), Turkish): on every push the Android app now calls and is called by Chrome on a real Android emulator (Android 16) and sound is measured both ways (Telecom on and off, the app in front and in the background answering from the notification, the audio server restarting). Found: the caller stayed on "calling…" when the other side answered very quickly; Android's call system (Telecom) never engaged on Android 13 and later (the new feature name was not recognised); when the step that puts the microphone on the sender hung once, the microphone could stay off for the rest of the call (it now gives up after 4 s and tries again); when the phone's audio device stops during a call (no microphone frames, or arriving audio not played) the call now carries on with a new connection by itself, where before both sides heard nothing.
- **Connection diagnostics** ([docs/SES-SORUNU-4-2-3.md](docs/SES-SORUNU-4-2-3.md) §7, Turkish): **⋯ → Connection diagnostics** in the call controls opens a report refreshed every second; **Copy** puts it on the clipboard as plain text. It holds the app and server versions, every state of the connection (ICE, DTLS and its ciphers, the selected candidate pair, a summary of the candidates), each line's direction, codec and packet counts (sent, received, the loss the server reports), the microphone's state, Telecom and the audio mode on Android, the last 20 signalling/ICE events and the last SDPs (addresses shortened, ICE password and fingerprints removed). The server now counts what it receives from each participant (STUN/DTLS/RTP packets per SSRC and payload type, decrypted audio/video frames, what was forwarded to whom, when DTLS came up, the address packets come from, the codecs and RED negotiated) and tells it to that person only through the new `voice.diag` method (PROTOCOL §10.6; the others as counts, without addresses): the report says "The server received from you: N audio packets…". One-line `voice:` entries go to the server log (on connecting, on leaving, and when someone who may speak and is not muted sent no audio for 30 s): `journalctl -u magnupd | grep voice:`. The call screen's warning now says where the sound breaks — the encrypted audio connection could not be set up, the microphone's line is not set to send, the server receives no audio from you, no audio arrives from the server — with a **Diagnostics** button that opens the report; these checks and "your microphone isn't reaching the others" now run on every platform (Android only before).
- **Notifications on every platform** ([docs/BILDIRIMLER-4-2-3.md](docs/BILDIRIMLER-4-2-3.md), Turkish). **On the web, calls were missed while in another tab:** the web app handled what the server sent on a 50 ms timer, and Chrome slows a background tab's timers down to once a minute; a call often ended unseen. Every message is now handled as it arrives. The notification permission is asked from the app's own banner (**Turn on**), not at page load (browsers hid or refused the unprompted question, so no notification ever appeared). An incoming call while the tab is in the background or the window is unfocused shows a persistent system notification with **Answer / Decline**; the tab rings, its title flashes "📞 Call: X" and its icon gets a green dot; all of it goes when the call is answered, declined, cancelled or answered on another device, and a missed call leaves "Missed call". The unread count is in the title and on the icon. When notifications are blocked, Settings → Notifications → Browser notifications says how to allow them.
- **Also with the tab closed (Web Push):** while the browser runs, messages and calls (with buttons) arrive; the contents are encrypted for that browser only (RFC 8291) and signed by the server with VAPID (RFC 8292). Server: `push.vapid`, `push.register {kind: "webpush"}` (PROTOCOL §40).
- **Clicking a notification** goes to the same place on every platform: the window or tab comes to the front (from the Windows tray and a minimised Linux window too), the right server, conversation and message open (a private conversation's window is opened if needed); on a call, Answer answers, Decline declines without opening the window, the notification itself shows the ringing card. With the tab closed the app opens at that conversation. In-app notifications (toasts, the bell list) go to the message too. One place decides what a notification shows and where a click goes (`NotificationRouter`).
- Linux and Windows: Answer / Decline on call notifications (an incoming-call toast on Windows); on Windows a local toast of a closed app opens the app at the conversation.
- Android: tapping a message notification opens exactly that conversation and message, also from a cold start; notifications are grouped per server (with a summary); reading a conversation clears its notifications.

## 4.2.2 — 2026-12-24

- Android: **Use Android's call system** switch in Settings → Phone (on by default). If a phone has audio trouble with Telecom, turn it off and the app works as in 4.2.1.
- **Call audio and video quality** ([docs/MEDYA-TESTLERI.md](docs/MEDYA-TESTLERI.md), Turkish): calls were measured for the first time with real browsers (real libwebrtc) under impaired networks (`tools/e2e/`). **The web app never played the other side's audio** (the packets arrived, but there was no element to play them): fixed. **Redundant audio (RED)**: every audio packet also carries the two frames before it; at 5 % loss the share of invented ("concealed") audio fell from 4.5 % to 0.2 %, at 10 % loss from 8–11 % to 0–0.4 %. The ~90 kbit/s of empty padding sent to every listener of a voice call is gone. Muting and releasing push-to-talk no longer turn the last syllable into a buzz. After a 3 s network dropout video comes back as soon as the network does (was 4–5 s later); the 3 s freeze in the first seconds of a call and for late joiners is gone.
- **The web app reports its real version:** 4.2.x web builds said 4.1.0 (the number was hard-coded); packaging now passes it and a test keeps the versions in step.
- **Microphone reliability on Android** ([docs/ANDROID-ARAMA.md](docs/ANDROID-ARAMA.md), Turkish): when the phone's microphone was left muted system-wide (by another calling app, a phone call or an earlier call), it is unmuted on joining; before, packets went out carrying only silence. The audio session is really released after a call (the peer connection is now disposed): the phone no longer stays in "call" audio mode after the first call, and every call starts its audio session afresh. Putting the microphone on the sender is retried by itself when it is refused for a moment. New: the call statistics show whether your microphone reaches the others; if not, the app first repairs it by itself (puts the track on again, reopens the microphone), and otherwise the call screen says "Your microphone isn't reaching the others" or "Your microphone only gives silence". On Android the microphone settings are sent only under the names libwebrtc reads.
- **Call notification that kept ringing**: an incoming call while the app is in the background now goes away at once when the caller hangs up before it is answered. Cause: without "Always connected" the connections are put to sleep 45 s after the app goes to the background, and a ringing call was not taken into account; a call that came in near the end of those 45 s lost its connection while ringing and the hang-up could not arrive. Now the connections are not put to sleep while a call rings or runs, a ringing call's dropped connection reconnects at once, and a late ring push does not ring a call that is over.
- **Android's call system** (Telecom, self-managed, like WhatsApp/Telegram): answer, decline and hang up a Magnup call from a Bluetooth headset, a car or a watch; a phone call answered during a Magnup call puts the Magnup call on hold ("On hold", then "Tap to resume"); the phone knows it is in a Magnup call; the call's sound route (earpiece, speaker, Bluetooth, wired headset) is shared with the system and the headset's mute button works. On phones without Telecom calls work as before.
- Android, calls with the phone locked: with "Always connected" on, the connections are checked about every 10 minutes while the phone sleeps and a dead one is reopened at once; when the network changes (Wi-Fi ↔ mobile) all background connections are checked at once too; the phone is kept awake briefly while an incoming call's notification is shown. Settings → Phone: when the phone has no push service at all (no Google services or UnifiedPush app) it now says "Calls can't wake this phone" (before, nothing was shown); with "Always connected" on and battery optimisation on, a separate warning.
- Independent review fixes ([docs/TUR-25.md](docs/TUR-25.md), Turkish): a phone whose connection dropped while ringing also stops ringing when the call is answered on another device (by push); on the web a person's microphone and screen sound arriving together no longer play twice; on Android answering and declining from a headset or car works while the app is open; the same call is not handed to Android's call system twice; turning "Always connected" off also stops the keep-alive alarm while Yakındakiler runs; a redundant audio packet never exceeds one datagram; `third_party/str0m` is listed in the license table.

## 4.2.1 — 2026-12-24

- **Calls** ([docs/ARAMA-AKISI.md](docs/ARAMA-AKISI.md), Turkish): on phones an incoming call fills the screen, with large labelled Decline and Answer buttons (Answer without camera / with video for video calls) that stay on the screen at any screen and text size. After Answer it shows "Connecting…" and a second tap does nothing (in 4.2.0 a second tap dropped the call). Fixed: when you called from the computer, your phone (or the other way round) took the call over once the other person answered. Decline while the answer is on its way no longer joins the call. Decline without a connection closes the ringing screen at once and the "no" is sent when the connection is back. An answer lost with the connection is sent again. Calling each other at the same moment no longer shows a wrong "in another call" error; the incoming call can be answered. Calling again right after hanging up is no longer refused. A call without a microphone (none, or permission refused) ends and says why.
- On phones the in-call Hang up button is no longer cut off when the buttons do not fit; the rest go into a "More" menu.
- Server: a call stays on the device the caller started it on and the device the callee answered on; the caller's other devices get `answered_elsewhere`. An answered call whose two people are not both in its room 30 s later ends (before, the other person waited for ever). A device that was away when its call was answered gets `call.state active` after `ready`. A second `call.accept` from the same device gets the same reply. Protocol: PROTOCOL §10.5.
- **Incoming calls on Android can be answered in every situation** ([docs/ANDROID-ARAMA.md](docs/ANDROID-ARAMA.md), Turkish): on a locked or sleeping phone a call now shows a native call screen at once (caller, big **Answer** and **Decline**) instead of the app; before, the ringing stopped when the call opened full screen and nothing on screen could answer it while the app was starting. Tapping the notification no longer removes it (it rings until the app's ringing card is up). The notification's **Decline** does not ask to unlock and does not open the app. A volume button on the call screen silences the ringtone. Leaving the app (power button, home) while its ringing card is up keeps the call ringing as a notification (full screen when locked).
- Android, "Always stay connected": when the phone kills the process (some makers do on swiping the app away), after a reboot or an app update, the connection comes back without opening the app; before, the notification looked connected while nothing was, and calls did not ring.
- **Interface audit** ([docs/ARAYUZ-DENETIMI.md](docs/ARAYUZ-DENETIMI.md), Turkish): every screen and dialog was checked on small phones (320×568, 360×640), with the keyboard open, on a phone held sideways, on a tablet and on the desktop, at 100%, 160% and 200% text size, in Turkish, English and long right-to-left pseudo texts; the overflows, off-screen buttons and small touch targets found were fixed. Highlights: the chat window no longer overflows on a sideways phone or with the keyboard open (it scrolls if it must, the messages stay in sight); **Retry now** in the connection strip is always reachable on phones; the send button is 48 px on phones and has a name for screen readers; on small phones search and video call move into the ⋮ menu so the name stays readable; the theme editor, Server settings → Roles and Saved messages are single-column on phones; about 50 dialogs with long content scroll at large text sizes; dialog side margins are 16 px on small phones.
- Fixes: the bulk delete dialog failed when it opened; leaving the games page while it loaded failed; fixed-width snack bars failed on 320 px phones; bulk delete showed its "hours/messages" unit in Turkish in English too; a channel row appeared to screen readers as an extra unnamed button; double-tapping the buttons that turn on two-step verification or save radio stations or templates sent the request twice.
- **Screen sweep** (`app/test/ui_sweep_test.dart`, `ui_sweep_dialogs_test.dart`, `ui_a11y_test.dart`): tests that build the main screens and 47 dialogs in all of these conditions and look for overflows, exceptions, main buttons off screen or covered, and unnamed touch targets; they run in CI on every push.

## 4.2.0 — 2026-12-23

- **Windows app** ([docs/WINDOWS.md](docs/WINDOWS.md), Turkish; karar 0058): through the Microsoft Store (MSIX; the Store signs and updates it). Closing the window keeps it running in the notification area (tray); tray menu (Open, Status, Quit), unread mark on the tray icon and the taskbar button, "Start with Windows" (starts in the tray), a single instance. With the app fully closed, the Windows Push Notification Service (WNS) brings a content-free "New message" and an incoming-call notification with Answer/Decline; the buttons act only when the call's signature (PROTOCOL §36) checks. Game pages open inside the app with WebView2. The package is built in GitHub Actions.
- **Passkeys on Windows** (Windows Hello, karar 0061 D.8): sign in with a passkey (with or without a name) and add one under My account → Passkeys in the Windows app, through Windows' own WebAuthn (`webauthn.dll`); security keys (FIDO2) work too. The Android and web rule holds: the app asks only for passkeys of the connected server's domain (or a parent domain). Needs Windows 10 version 1903 or later; on older versions the passkey buttons are not shown. No server change. The Linux desktop still has no passkeys.
- Security notes closed ([docs/TUR-24.md](docs/TUR-24.md), Turkish): on Android the notification's **Answer** button now works after the call opened full screen on a locked phone (each button has its own token); incoming call notifications are told apart by account and call id (two servers may use the same number); many "back up now" at once can no longer exceed the limit of 10; a cap (200) on code mail tasks retrying at once per server (beyond it, one try).
- Independent review (4.2, [docs/TUR-24.md](docs/TUR-24.md), Turkish): in an encrypted channel a plain message from before encryption can no longer be edited with plain text; an encrypted channel can no longer be opened up by allowing `VIEW` to @everyone; the app opens a channel's encrypted message only in that channel's window; a member removed from the channel cannot edit their old encrypted message.
- Encrypted channels are remembered (4.2, [docs/SIFRELEME.md](docs/SIFRELEME.md), Turkish): the app remembers on the device every channel it has seen encrypted (by the channel's server id and encryption id; a rename carries it over). If the server later reports the channel unencrypted, with another encryption id or a lower epoch, the channel stays encrypted, no plain text is sent and a warning is shown in the channel. Plain messages that arrive in an encrypted channel after encryption was turned on are shown with a "⚠ Not encrypted:" mark. The channel object has a stable `id` (PROTOCOL §39.5).
- Protocol: `push.register` takes `kind: "wns"` (a Windows channel URI, `https://*.notify.windows.com` only), PROTOCOL §37. The server keeps no pending queue for Windows channels and sends their wake-ups to the gateway with the account's language.
- Push gateway (`magnup-push`): Windows Push Notification Service (WNS); credentials in `/etc/magnup-push/wns.json` (optional; without it WNS is off). The toasts' words are the gateway's own, not the server's; channel URIs are checked and redirects are not followed. **Update the gateway before the servers.**
- **Scripts in English** (karar 0059): names, messages and comments. `derle.sh` → `build.sh`, `derle-android.sh` → `build-android.sh`, `paketle-sunucu.sh` → `package-server.sh`, `paketle-site.sh` → `package-site.sh`, `paketle-android.sh` → `package-android.sh`, `android-imza.sh` → `android-sign.sh`, `magnup-guncelle.sh` → `magnup-update.sh`, `packaging/server/kur.sh` → `packaging/server/install.sh`, `imzala.sh` in the Android package → `sign.sh` (output in `signed/`, `BENI-OKU.txt` → `README.txt`), `site/kur-site.sh` → `site/install-site.sh`, `tools/imza-anahtari-olustur.sh` → `tools/create-signing-key.sh`, `tools/surum-imzala.sh` → `tools/sign-release.sh`. The install command is `curl -fsSL https://magnup.com/install | sh`; the old `/kur` address is gone. `magnup-update.sh` options are English (`--server`, `--skip-deb`, `--skip-android`, `--skip-site`, `--keep`, `--yes`, `--dry-run`); the old Turkish options keep working, with a warning, for one more release. Old file names are still read: `~/.magnup/guncelle.conf`, `~/.magnup/imza.pub` (new: `release.pub`), `~/.magnup/magnup-yukleme.jks` (new: `magnup-upload.jks`), `packaging/surum-imza.pub` (new: `packaging/release.pub`). The installer again recognises the setup address at the end (`/setup#…`).
- CI: tests on every push on Linux (`.github/workflows/test.yml`), the Windows Store package in `.github/workflows/windows.yml`.
- **magnup.com completed** (karar 0060): a separate **Privacy Policy** page that works without JavaScript (re-checked against the code: session IP, Windows notifications, directory and catalog IPs, link previews the app fetches itself, the data controller and how to apply, transfers abroad), **Terms of Use**, **Imprint and contact**, a **Help center**, a **Self-hosting guide**, a live **Status** page, **Press and brand** (logo files, colours, ready-made copy, brand rules, a zip), a **Blog** with RSS feeds; all in Turkish and English (`/en/…`), and the language switch goes to the page's other version. The home page gains GitHub links, a tour video made from real screenshots and a gallery, an honest comparison with Discord, Slack and Matrix, a Windows (Microsoft Store) download card, an updated roadmap, new questions and "Stay up to date". Company details live in one file (`site/company.json`); empty fields show as "[to be filled in]" and packaging warns. `sitemap.xml` and `robots.txt`.
- Push gateway: `/health` sends a CORS header (the status page checks it from the browser).
- **Connection log** ([docs/OZELLIKLER-4-2.md](docs/OZELLIKLER-4-2.md), Turkish; karar 0061 §C): connecting to a Magnup server writes each step into the server window, like IRC clients do: connecting, connected (address; TLS version, key exchange and cipher suite; on the web what the browser can tell), signing in / signed in, the server's name, magnupd version and creation date, user/online/channel counts and the welcome text (MOTD). On failure it says why (address not found, timeout, refused, certificate, TLS, not a Magnup server, protocol version, sign-in refused, closed by the server) and when, at which attempt, it tries again. While a server is not connected, every window of it shows a strip with a countdown and **Retry now**.
- **Every public channel in the sidebar** (like Discord): everyone who can see a public channel is a member automatically, and a new one appears at once. Who leaves or is kicked stays out until they join again themselves. **Hide** a channel you don't want (on all devices; it waits in "Hidden channels") or **mute** it. The channel list is always one click away in the sidebar. Private channels are unchanged.
- **Saved messages on all your devices:** saved messages of Magnup accounts are kept on the server (which message, not a copy); the device's earlier list moves there on the first connection. You can keep them on this device only. Encrypted private messages and IRC messages always stay on the device.
- **Media and files:** a channel's or a conversation's pictures, videos, files and links in one window, page by page. In encrypted conversations, what this device has opened is added.
- **Add to calendar:** an `.ics` file from an event card (desktop and web); on Android the calendar app opens, filled in.
- **What's new** after an update: once, on the first start, with a link to the blog post; again from Settings → About.
- **The theme follows the system:** your light and dark theme by the system's mode.
- **Text size** up to 160% and on top of the device's text size setting; screen reader labels for icon-only buttons, channel rows read in one go.
- Protocol (PROTOCOL §38): `ServerInfo.created`, `ready.stats`, `ChannelState.hidden`, `channel.hide`, `saved.list/add/remove/clear`, `media.list`, events `channel.hidden`, `saved.added/removed/cleared`; features `public_channels`, `channel_hide`, `saved`, `media`, `stats`. Schema 35.
- **Calls** ([docs/GORUSMELER-4-2.md](docs/GORUSMELER-4-2.md), Turkish; karar 0061 §A):
  - **A phone camera no longer shows sideways:** the server did not forward the rotation the phone sends (RTP video-orientation); now it does. Once the server is updated this also fixes older apps.
  - **Less choppy and robotic sound:** after a lost audio packet the server waited 60 ms and then released the sound in a burst; it no longer waits. At 10 % loss the listener's delay spikes fell from 60 ms to 3 ms and breaks over 100 ms from 7 to 0.
  - **Every participant's connection quality** (good / fair / poor) shows in the list and on picture tiles; the server measures round trip and packet loss (`voice.quality`, PROTOCOL §10.4).
  - **Calls on restricted networks:** TURN also runs over TLS; on its own on the HTTPS port (443) with `tls.mode = "auto"`, behind a reverse proxy with `voice.turn_tls_port` ([docs/SUNUCU-KURULUM.md](docs/SUNUCU-KURULUM.md), Turkish).
  - On Android the echo cancellation, noise suppression and automatic gain settings now take effect (the phone ignored them before).
  - **Calls in a small window on phones** (picture in picture): leaving the app during a video call keeps the picture playing in a small window.
- **Incoming calls on Android fixed:**
  - Swiping the app away from the recent apps left "Always connected" holding the connection while nothing read calls or messages (and the server, seeing the phone online, sent no notification). The app's Flutter side now keeps running after that, and reconnects when reopened.
  - A call whose end the app missed (the connection was down at that moment) silently dropped every later call, even with the app open, until the app was restarted. The server's word now counts; a stale call no longer holds the line.
  - With notifications or the "Incoming calls" category turned off, the app rings itself and warns in Settings → Phone.
  - When the server cannot wake the phone (no Firebase key on its push gateway, no gateway) the app says so in Settings → Phone, and a caller gets a note that the other phone cannot be woken. Protocol: `call_push` in the `push.register` reply, new `push.status`, `push` in the `call.start` reply (PROTOCOL §13, §10.4).
- Push gateway: `GET /v1/status` (`{fcm, wns, version}`); `503` for wake-ups without a Firebase key. **Update the gateway first.**
- **End-to-end encryption in channels** (karar 0061 §B; details in docs/SIFRELEME.md, Turkish): the manager of a private text channel turns it on from the channel menu (with a warning; **it cannot be turned off**). Only members' devices read its messages, edits, files and voice messages. Each device has its own sender key for the channel, handed to the members' devices over the existing encrypted private sessions (Double Ratchet); the key moves on with every message and every message is signed. New members read only what is sent after they join (the server leaves earlier encrypted lines out of their history); members who leave, are removed or lose a device cannot read later messages (the server's epoch goes up, messages and keys under an older epoch are refused, senders make new keys). Keys are also renewed weekly or every 5000 messages. A lock in the header with details (members who cannot read, members' safety numbers); a line that does not open says "waiting for the key" or "sent before you joined". Encrypted history backup and several devices work as in private messages. Search, server link previews, bots and bot commands, webhooks, scheduled messages, polls and forwarding do not work in an encrypted channel; a report carries the decrypted text only if the reporter ticks it. 4.1 apps see "This channel is end-to-end encrypted; update" instead of the messages and cannot post plain text.
- Protocol (PROTOCOL §39): `Channel.e2ee {id, epoch, since, by}`, `channel.e2ee.enable`, `e2ee.channel`, `e2ee.skey.send`, `e2ee.skeys`, `e2ee.skeys.ack`, event `e2ee.skeys`; `e2ee` with `v: 3` for `msg.send`/`msg.edit` (stored as `extra.e2ee_ch`); `excerpt` for `report.create`; feature `e2ee_channels`. Schema 37 (`channels.e2ee_*`, `e2ee_skeys`, epoch triggers).

## 4.1.0 — 2026-12-23

- **Verification e-mail missing on first registration fixed** ([docs/EPOSTA.md](docs/EPOSTA.md), Turkish): the code e-mail was sent in a single try and was lost when the recipient's mail server turned the first message away for now (greylisting); a reset e-mail sent later from the panel arrived because it was the second try. Code e-mails (registration, resend, password reset, panel) are now sent in their own task, tried again for 20 minutes after a temporary failure (not once the code was used or replaced), do not hold up the reply and still go out when the connection closes. Direct delivery tries every address of an MX (IPv4 first) and still encrypts to mail servers whose certificate does not match. Every failed try is logged with its reason; the app and the panel say when the e-mail is late or could not be sent.
- A new member who tried to log in with their e-mail address before entering the code got no verification code ("send again" and verification knew only the username); the e-mail address now works too.
- **End-to-end encryption hardened** (PROTOCOL §35): the first-stage key is now signed by the account signing key (`ksig`), so the safety number covers it too; the app pins each person's key and does not use an unsigned change. A conversation with forward secrecy no longer drops to the first stage silently, and a known key that disappears no longer makes messages go unencrypted. Opened-message storage and session repair are bound to sender and conversation. Nearby private messages go through the same checks. Accounts set up with earlier versions add the signature by themselves; 4.0 servers and apps keep working.
- Encrypted attachments: the cache of decrypted files is bound to the file key; files opened on disk go into a folder only the user can open; downloads are limited in size and time.
- Nearby (same network): limits on connections that have not finished the handshake and on dials started by beacons.
- Security (logins and sessions): e-mailed codes have a cumulative per-account limit (10 wrong per 15 minutes, 30 per day); a password attempt is counted before it is checked; IPv6 addresses count by their /64; bot and webhook accounts cannot reset a password.
- Starting a pending registration again keeps its first password; closing registration drops pending sign-ups; invites of people who may no longer invite stop working; `silinmis-` names cannot be registered.
- Logging out closes every connection of the session; revoking a session, a password reset, suspension and deletion also end calls, game pages and nearby certificates at once.
- Two-step login: a code works once; with it on, adding a passkey asks for the code too (app and panel). The two-step rule for admins applies to every panel request and to `/announce`; only the owner changes it and the audit log's lifetime (at least 7 days).
- Scheduled messages are not sent for suspended or deleted accounts or bots without the scope; deleting an account removes its passkeys and devices; panel changes are written to the audit log; a muted webhook cannot post; direct mail goes to public addresses only.
- Server: resetting a bot's token, changing its scopes and deleting it, lifting a suspension and lifting a channel ban now follow the rank rule (only for those below you; the owner for everyone).
- Server: backup settings are the owner's; backups made with "back up now" are not rotated (admins may make at most 10). The notification gateway and the audit log retention are the owner's too.
- Server: the panel's file list gives admins no link to files in private messages or files not sent yet.
- Server: giving a role, tournament prizes and channel permission overrides are limited to one's own permissions and rank; a prize role is checked again when it is given. Tournament announcements go only to a channel the creator may write in.
- Server: a channel mute survives leaving and joining again; moving a channel into another category removes those who cannot see it; losing the connect or speak permission takes a person out of the voice room or mutes them.
- Server: scoped bot tokens cannot use methods no scope names (unless they hold every scope); bot tokens do not open the panel.
- Server: smaller fixes (deleted interest roles, "add everyone", bot commands of muted members, automod alerts, telsiz turns, encryption keys on account deletion, a catalog bot's webhook, address limits, the export limit).
- The update script compares package versions exactly and checks a `.sha256` next to each package when present; the packaging scripts write `.sha256` files.
- App: the buttons of the incoming call notification work only when they come from the app's own notification; a call notification that matches no account no longer leaves the app over the lock screen. Call pushes and call state apply only to the account they belong to; a server's own name no longer stands in for another server's address. With UnifiedPush only encrypted call pushes ring.
- App: passkey sign-in and adding a passkey work only for the domain (or a parent domain) of the server the app is connected to (Android and web).
- App: links from servers (images, files, bot cards and buttons, source code link, data export) and played addresses (radio, voice messages, walkie-talkie) are opened only when they are http(s).
- App (Android): waiting messages are fetched from each server separately, with time and size limits; a slow server no longer holds up the others' notifications. Notifications are kept apart per account, so different servers' notifications no longer replace each other.
- App: "Delete everything" also removes the profile, server and people data from the settings file, removes the phone's push registration from servers and renews the push address. Removing a server removes its push registration too.
- App: bot interactions and profile pictures are kept per server; reactions of blocked people are hidden at game tables; leaving a table also leaves the table's voice room.
- App: numbers sent by servers in games (quiz, card table, tavla, tournaments) are bounded; attachment downloads, upload replies and IRC lines have size limits; automatic IRC CTCP replies go only to people and only a few at a time; local history is pruned while the app runs.
- App: link previews of local network addresses (192.168.x.x, .local…) load only on a click. On Linux notification text is shown as plain text; voice recordings are written to a temporary folder only the user can open and deleted once sent.
- App (Android): the number of Bluetooth connections open at once in Nearby is limited.
- Server: avatar processing (member avatars and IRC pictures) shares one memory budget; pictures are cropped and scaled without a full-size copy. 20 avatar changes an hour per member.
- Server: UnifiedPush targets, the directory sync, the bot catalog and the radio's now-playing request no longer reach inside addresses (on servers without a domain too); `[bots] allow_private_hosts` for development. The private address list now covers local NAT64, 6to4, site-local and reserved ranges.
- Server: TURN allocations are limited per user (8) and per address (64), 16 TCP connections per address, and replies to unauthenticated UDP requests per second. The media port takes 8 ICE-TCP connections per address, and the first packet must be an ICE check.
- Server: the media thread's packet queue is bounded; a packet from a new address is checked only by the connection it names.
- Server: speaking, camera and screen permissions and server mutes apply to the media lines actually opened; at most four lines per participant are forwarded.
- Server: ending a call no longer removes the callee from another voice room; a game table's voice room follows channel access; sending to the audience and lifting a server mute need a higher rank; voice ends at once for a session that was ended.
- Server: the directory keeps several registration tokens per server, each good for one try; `:443` is not part of a name; reports have an overall cap. The catalog caps pending entries, counts IPv6 per /64 and binds an approval to the reviewed version.
- Server: `game.ticket` is capped per person; in chess only the side to move plays during a draw offer; `/unwarn` follows the rules of `/warn`; `/member` and `/stats` count public channels only; the upload quota holds for parallel uploads.
- Server: WebSocket connections that have not logged in are limited to 32 per address and must send `hello` within 30 seconds. The Lua pattern cost check counts start positions.
- Push gateway (`magnup-push`): the address limit runs first, its tables are bounded, and the proxy's address is read from the right.
- **Linux updates are signed** (docs/SURUM-IMZA.md): the desktop app installs a new version by itself only when it is signed (`.deb.sig`) with the Ed25519 key built into the app; unsigned or badly signed packages are not installed. A build without the key opens the download page. The packaging scripts and `magnup-guncelle.sh` sign and check.
- Server install: the root helper that installs Postfix no longer follows links (symlinks) in magnupd's folder.
- magnup.com: Caddy's admin interface listens on a socket only Caddy can open instead of a local port; the site installer's validation log is no longer a fixed file in the shared /tmp.
- Dama: the capture search finishes in bounded time and memory in positions with many kings (the sequences that take the most are still found exactly; the choice list has at most 256 moves).
- Turning on two-step login and replacing the encryption key also ask for the account password (PROTOCOL `password_required`). In 4.0 and older apps these two actions stop working until the app is updated to 4.1; the app says an update is needed. Adding a passkey while two-step login is on now also asks for the code, so in 4.0 apps that too waits for the update (they say a two-step code is needed).
- Incoming call notifications are authenticated (PROTOCOL §36): the app gives each server its own call key, the server signs the notification with it, and the phone rings only for a notification that checks out. Calls from servers before 4.1 no longer ring from a push; while the app runs they arrive over the connection. The push gateway (`magnup-push`) passes the new field; update it before the servers.
- Server: TURN credentials are bound to the login session and stop working shortly after the session is revoked or the account is suspended or deleted. ICE-TCP and TURN-TCP connections run as tasks instead of threads.
- Server: a replaced or removed profile picture's file is deleted when no other account uses it; unused old files are removed by the hourly cleanup. IRC profile pictures are removed 90 days after their last upload (configurable in the panel).

## 4.0.1 — 2026-12-23

- **Notifications on phones** (karar 0054): the bell is now in every window's header; tapping it opens the notifications in a sheet from the bottom (the list used to fall off the screen). On wide screens the list stays inside the window and opens above the bell when there is no room below. The bell counts the notifications of every server and shows a dot when only another server has a mention or a private message. Above the list, "Activity on other servers": a tap opens that server where the news is. The badges on the server rail count the Magnup inbox too. A reply to my message in a channel notifies like a mention. Notification cards fit narrow screens.
- **The server menu is that server's own** (karar 0054): the menu opened from the server name no longer lists every server (switch servers from the rail). Magnup servers: Channel list, Server settings (with the permission), Rules (when there are any), Nearby, I'm safe, My account; IRC servers: Channel list, Oper login or the IRC operator panel, Ignored. Both: Connect/Disconnect, Edit server, Remove server.
- **Android icon on white** (karar 0054): the adaptive icon and the icon on older Android versions have a white background with the same mascot. The splash screen and the window background stay dark.
- **Calls that ended as soon as they were answered are fixed** (karar 0054): on a 4.0.0 server the media thread spun on a timer for ever as soon as audio or video had to go to someone whose connection was not up yet: the callee's connection never came up, the apps left the room after 10 seconds and that ended the call. The stuck thread stopped every call and voice room until the server was restarted. The server fix alone is enough: 4.0.0 apps work without an update. Details (Turkish): [docs/GORUSMELER-4-0.md](docs/GORUSMELER-4-0.md#401-düzeltmesi).
- The server forwards no media to a participant whose connection is not up; once it is, pictures start on a fresh keyframe. The log records how each call ended (`arama N bitti: …`) and a media thread that does not answer.
- App: a caller's connection made while it rings no longer hangs up the call when it fails (no `voice.leave`); the call joins again once answered.

## 4.0.0 — 2026-12-22

**Highlights:** **commands in English** and **multiple languages** (app, server and panel in Turkish and English); **calls** start faster, survive network changes and keep the voice on bad networks; an **incoming call notification** while the app is closed (full screen on the lock screen).

- **Commands are English and the same in every language** (karar 0053): `/dice`, `/coinflip`, `/poll`, `/game`, `/radio`, `/events`, `/remind`, `/status`, `/rules`, `/snippet`, `/help`; moderation `/kick`, `/ban`, `/mute`, `/slowmode`, `/clear`, `/topic`, `/announce`. Option names are English too (`/ban user duration reason`). The Turkish names are gone. Durations are `10m 2h 1d 1w` (the old `10dk 2sa 1g 1hf` still work). Descriptions in the menu are in the reader's language, and a word of the description finds a command too (`/help zar`). The panel's command settings move to the new names.
- **Every text the server writes is in the reader's language:** errors, channel system lines (everyone in a channel sees their own language, in history too), command answers, game and tournament texts, e-mails and notifications. The language is the one the app reports, or the account's; `account.update {locale}` changes it (PROTOCOL §34).
- **Admin panel in English and Turkish:** opens in the browser's language, with a language menu in the sidebar; the choice is remembered. Ready for right-to-left languages.
- **Bot API:** optional `description_i18n` for commands and options; bots may now register a built-in command's name too (listed as `name (Bot)`).
- **Errors:** `{code, msg, key, args}` — `msg` in the connection's language.
- **Store bot commands are English too** (karar 0053 Ek 2): `/level`, `/leaderboard`, `/feeds`, `/scheduled`, `/giveaway`, `/pick`, `/teams`, `/warn`, `/warnings`, `/unwarn`, `/stats`, `/member`; options `user`, `prize`, `duration`, `winners`, `options`, `count`, `people`, `reason`, `all`. The Turkish names are gone; installed bots switch to the new names on upgrade and the panel's command settings move with them. The bots' answers, cards and panel forms are in the reader's language; congratulation, counter and announcement texts take English placeholders (`{user}`, `{level}`, `{members}`, `{server}`, `{date}`…) alongside the old ones.
- **The remaining server texts are translated too:** call and voice errors, call records ("📞 Missed voice call" in each reader's language), the server directory and community catalogue, Lua script errors, the AzuraCast hook, DNS help, tournament reasons, the README in data exports (in the account's language). The `magnupd` command line and the server log stay Turkish.
- Database schema 33 (`users.locale`, `bot_commands.description_i18n`) and 34 (new names of store bot commands).
- **A smaller server program:** with fat LTO and a single codegen unit `magnupd` went from 36.9 MB to 31.1 MB (compressed 14.8 → 13.3 MB).
- **Calls, server** (PROTOCOL §10.3):
  - One person on a slow connection (over TCP) no longer stalls every room's audio (longest gap measured 429 → 31 ms).
  - A single lost audio packet no longer silences that person for ~300 ms (longest gap at 3 % loss 350 → 100 ms).
  - Speaking indicators go only to the people in the room, as the new `voice.speaking` event, instead of the whole participant list to every channel member.
  - Less data in silence: the server asks for Opus DTX.
  - Audio first on bad networks: when the link is short, pictures pause and the voice stays; pictures not on screen are not received (`voice.layers` "off"); layers are chosen from measured bitrates.
  - A dropped connection keeps the call for 30 s; the app continues with `voice.resume` and an ICE restart.
  - The caller prepares its connection while it rings; the server may send its offer before the connection is up.
  - Calls reach closed apps: a high-priority call notification to phones (FCM, UnifiedPush) and `call_end` when it stops ringing; calls ring 45 s; at most 5 calls a minute per person.
  - TURN: no thread per allocation, a bounded queue for TCP, 2000 allocations.
  - Measurement tool: `examples/voice_bench.rs`.
- **Calls, app** (karar 0053 §B):
  - **Faster start:** joining the room, opening the microphone and setting up the connection now happen at the same time; in a video call the camera opens along with them (no more 100 ms polling loop). The caller connects while the phone rings, so sound flows as soon as the other side answers; pressing "answer" opens the microphone while the server hears it. Signalling is processed in order: a server offer that arrives before ours is answered is no longer lost.
  - **Nothing is sent while muted** (before, 50 empty packets a second went out); in pauses Opus DTX sends almost nothing.
  - **Calls survive network changes:** switching between Wi-Fi and mobile data, a dropped network or a reconnected server link no longer ends the call; it recovers on its own and shows "Reconnecting…" meanwhile.
  - **Hidden video is not received:** tiles that are not on screen, another window, or the app in the background get no video; it resumes on return.
  - **On phones:** audio-only one-to-one calls start on the earpiece, video calls and rooms on the loudspeaker; the call screen picks earpiece / speaker / Bluetooth / wired headset; a Bluetooth headset takes over when it connects and hands back when it goes; the proximity sensor darkens the screen at the ear. Video from phones is now sent in several qualities (simulcast). When the app goes to the background the camera turns off (others see it) and comes back on return.
  - **Incoming call notification (Android):** a call that arrives while the app is closed or in the background rings full screen, also on the lock screen (call style on Android 12+), with the phone's ringtone and vibration; **Answer** / **Decline** open the app and connect. It disappears when the call is cancelled, answered elsewhere, or after 45 seconds. On Android 14 the full-screen permission is granted in Settings → Notifications → Phone. Phones without Google services get the same through UnifiedPush.
- **The app in English and Turkish:** every UI text lives in translation files (`app/lib/l10n/app_en.arb` is the source, `app_tr.arb`); on first start the device's language, English if it isn't available. Change it in **Settings → Language** without restarting; the language is sent to Magnup servers (`locale` in `hello`/`auth` and `account.update`), so server messages come in it too. Relative times, day headers and plurals follow the language; Turkish suffixes (#genel'de) only in Turkish ([docs/COK-DIL.md](docs/COK-DIL.md)).
- **App commands in English:** `/join`, `/leave`, `/msg`, `/away`, `/back`, `/list`, `/whois`, `/theme`, `/np`; the Turkish names (`/katıl`, `/ayrıl`, `/tema`…) are gone. `/leave` sends PART on IRC, `/part` still works. The command menu searches descriptions too (typing "zar" finds `/dice` in Turkish).
- **Ready for right-to-left:** layouts use start/end instead of left/right, so screens mirror once Arabic and Persian arrive. A few layouts that overflowed with longer languages were fixed (theme header, welcome screen, 101 table, game voice bar).
- **Call screens and notifications in both languages:** the voice bar, connection details, screen sharing, the audio route picker, the incoming/outgoing call card, errors and notification texts. Texts Android shows by itself (the incoming call notification, **Answer** / **Decline**, notification channels, the background notification) and message notifications while the app is closed follow the language chosen in Settings. Notification privacy note: message notifications carry no content; an incoming call notification carries the caller's name so the phone can ring.
- **Desktop and Android tell the server the language right away:** the Rust core sends the app's language in `hello` and `auth.resume`; local IRC notices ("Usage: …", "Could not connect: …") come with a key and are shown in the app's language.
- **Walkie-talkie:** "How long clips are kept" in channel settings offers the server's allowed values; only channel managers can change it, and the walkie-talkie screen shows the change at once.
- **Translation checks:** one `tools/i18n-check.py` checks the server, panel and app files: missing/extra keys, mismatched placeholders, ICU errors, unused keys and Turkish text left in code; it runs in the tests.
- **Independent review fixes:** a file, feed title, radio song or directory entry whose name contains a special Unicode character (U+FDD0–FDD2) no longer breaks channel history and live messages (the frame used to be cut, so the app could not load the history); the phone also rings when the server's name is very long (e.g. with emoji: the call notification is fitted to the push gateway's limit); when two devices answer the same call at once only one gets it. In the English admin panel error notices showed as green "success", now red; Turkish words left in the English panel (invitation, dismissed, cancelled, copy, the repeating event interval "every 3 weeks") are translated; the old `/kalıp` name left in the Turkish panel and docs is now `/snippet`; the site's command list uses the new names.

## 3.2.0 — 2026-12-22

**Highlights:** a redesigned **inbox** (Messages and Activity tabs, per-item read, swipe actions, mute, search); a thorough **security review**; code cleanup and clearly better **speed** (history 3×, joining a big channel 2.5× faster).

- **No lost events while connecting:** after logging in, `ready` is always the first event; whatever happens while it is built (new messages, presence, being added to a channel) follows right after it, in order. Before, such events could arrive ahead of `ready` and be overwritten by the snapshot (e.g. a channel you were added to while connecting showed as left); unread counts are not counted twice either (PROTOCOL §3.3).
- **The "Masan bekliyor" pill** no longer stays on top of dialogs, bottom sheets, menus and pushed pages on phones; it comes back on the main page.
- **101 on a phone on its side:** the pile, indicator, discards and hand info stand in columns at both ends of the table, so laid melds use its whole height. Phones with a notch and small phones keep a single-tier rack too (before, it fell back to three tiers and left no room for the table). In portrait the hand info no longer overflows on a narrow table.
- **Game tables on a phone on its side:** the bottom bar's buttons (reactions, phrases, voice, chat) moved into the top bar; the board is one row taller.
- **Security review** ([docs/GUVENLIK.md](docs/GUVENLIK.md), "3.2 denetimi"):
  - Administrators can no longer send a password reset code to, or close the sessions of, the owner or someone of their own rank; only the owner changes the mail settings; the dashboard's log page hides codes from administrators.
  - Login limits: 20 wrong passwords per address in 15 minutes (app and dashboard together), 10 wrong two-step codes per account in 15 minutes; the password asked again inside the app is limited per account too. Fewer password hashes run at once.
  - No push is sent to a UnifiedPush endpoint whose name resolves into the server's own network; a connection that stops reading events is closed at 10 000 queued frames; at most one verification code a minute to an address.
  - The dashboard and the web app cannot be framed by other sites (`X-Frame-Options`, `frame-ancestors`), `nosniff` on every answer; the IRC avatar limit can no longer be dodged with a fake `X-Forwarded-For`; the setup key is compared in constant time; `quick-xml` 0.41; `UMask=0027` in the systemd unit.
  - Independent review: behind a proxy that appends the address (like nginx) a fake `X-Forwarded-For` no longer dodges the login limit (the address is read from the right); bot token scopes cover the inbox too (`messages.read`).
- **Redesigned inbox:** two tabs. **Mesajlar** (messages): one row per private conversation (avatar, name, first line of the last message, time, unread count). **Etkinlik** (activity): mentions, replies and thread replies grouped per channel and message ("Ece and 3 others mentioned you in #genel", "Kerem replied to your message"), under day headers (Today, Yesterday, This week, Older). Opening the inbox no longer marks everything read: an item is read when you open it, plus a **Mark all read** button; read state lives on the server and is the same on every device. On phones swipe right to mark read, left to hide; on computers buttons show on hover. Search the inbox by person or text ([docs/GELEN-KUTUSU.md](docs/GELEN-KUTUSU.md)).
- **Mute:** a muted channel or private conversation stays out of the inbox, the unread count and phone notifications, on every device. Toggled from the item's menu or from **Notifications → Silent** in the chat's menu.
- **Protocol:** §17 extended: `inbox.activity`, `inbox.chats`, `inbox.unread`, `inbox.hide`, `inbox.mute`, `inbox.search`; `inbox.read` for groups, conversations and whole tabs; events `inbox.changed`, `inbox.muted`, extended `inbox.unread` and `inbox.new`; `inbox_muted` in `ready`. `inbox.list` and `inbox.read` from 3.0/3.1 apps keep working. Database schema 32 (`inbox_items`, `inbox_groups`, `inbox_prefs`).
- **Inbox on older servers:** the 3.2 app opens the inbox on 3.0/3.1 servers too (mentions and private messages one by one, as before); hiding, muting and search need a 3.2 server.
- **Inbox speed:** the list no longer scans messages on every open; items are written when a message is sent and the lists and counts are read page by page from indexes (a 3.0 review leftover).
- **Code cleanup and speed** ([docs/TEMIZLIK-3-2.md](docs/TEMIZLIK-3-2.md), Turkish): unused code, dashboard styles and dependencies removed (no feature removed). Server queries use cached prepared statements: in the 2 000-person benchmark, message history ~3 ms → ~1 ms, joining a big channel ~19 → ~7.5 ms, the old `inbox.list` ~5.3 → ~1.7 ms. Events go to all connections as one shared copy; poll votes and game invitations no longer run per-member queries in big channels. The app no longer redraws itself every second forever after someone stops typing in a window that is not on screen.

## 3.1.0 — 2026-12-21

**Highlights:** messaging through nearby phones when there is no internet (**Yakındakiler**) and the **Güvendeyim** safety check; push-to-talk **telsiz channels**; drag-and-drop ordering and **folders** in the server list.

- **Server folders:** the server list on the left can be reordered by drag and drop (at once with the mouse, after a long press on phones); dropping a server onto another makes a folder. Folders have a name and a colour (10 colours) and collapse or expand; a collapsed folder shows its first four server icons and the total unread count. **IRC networks share the same list**, mixed freely with Magnup servers and in the same folders. Right-click / long-press menu: Move up, Move down, Add to folder…, Name folder…, Ungroup folder; Alt+↑/↓ on the keyboard and custom actions for screen readers. The layout is kept per device; the old order carries over.
- **Yakındakiler ("nearby people"):** messaging with members of the same server through nearby phones when there is no internet or server: same Wi-Fi (Android and Linux), Bluetooth and Wi-Fi Direct (Android). Messages are carried **from phone to phone** (72 hours, at most 16 hops); the first phone to get online hands them to the server, where they show in the **#yakındakiler** channel and in private chats marked "sent without internet". Every message is signed with an identity the server issued (no forged senders); private messages are end-to-end encrypted. Off by default; offered above the chat when the server is out of reach. No Google libraries, only Android's own APIs. Not in the web app (browser limits) ([docs/YAKINDAKILER.md](docs/YAKINDAKILER.md)).
- **Güvendeyim ("I'm safe"):** the owner and administrators start an "are you safe?" poll; members answer **Güvendeyim** or **Yardım lazım** (need help) with one tap, with a short note and, optionally, an approximate or exact location (only administrators see it). Live counts and who has not answered; a new **Güvendeyim** page in the dashboard. Without internet, answers travel through Yakındakiler and count later.
- **Protocol:** §32 (`nearby.*`, `safety.*`, device-to-device frames); database schema 30.
- **Telsiz (walkie-talkie) channels:** a new channel kind, **Telsiz**, when opening a channel (app and dashboard). Hold the big button, talk, let go: the clip goes to the channel and plays for everyone in order. One person talks at a time; while someone talks everyone else's button is locked ("Deniz konuşuyor…"), 60 seconds at most. Space bar on computers. With "Otomatik çal" on, new clips play by themselves, on Android in the background too ("Telsiz: #channel" notification with a stop button; other apps duck while a clip plays). **Missed: N clips · Play all.** Clips are deleted with their files after 5 minutes; per channel 1 hour – 7 days or forever. Talking uses the existing **Speak** permission (everyone by default; restrictable per channel); moderators can cut a speaker off ([docs/TELSIZ.md](docs/TELSIZ.md)).
- **Protocol:** `ptt.state`, `ptt.talk`, `ptt.release`, `ptt.send`, `ptt.cut`, event `ptt.floor`; channel kind `ptt` and `Channel.ptt_ttl`; `msg.send` to a telsiz channel is refused (PROTOCOL §33). Database schema 31 (`ptt_channels`).
- **Yakındakiler security:** on every connection each side signs a fresh random nonce with its device key; someone showing another member's certificate can neither appear as nearby nor make us drop that member's connection. Names go only to devices that prove they belong to the same server; Wi-Fi beacons carry a tag that changes daily instead of the server id prefix (PROTOCOL §32.4, handshake version 2).
- **Yakındakiler hand-in:** the server's rules apply to messages that came without internet too: verification level, mute and slow mode in #yakındakiler, a limit per author (`verification`, `muted`, `slow`, `limit`); certificates only for verified accounts. Messages the server fails on no longer hold back newer ones: they wait and are retried, and their number is shown.
- **Telsiz:** during a phone call new clips wait and the queue resumes when the call ends; pressing again while your clip is being sent says "Önceki sesin gönderiliyor…"; setting the lifetime to forever only clears the expiry of clips.

## 3.0.0 — 2026-12-21

**Highlights:** Magnup is free software (AGPL-3.0); bulk delete in channels; four-player okey and 101 tournaments; a clock and premoves in dama; regional 101 rules; community games inside the app; passkey login without a username; IRC client certificates and SASL EXTERNAL; screen sharing with phone audio on Android; a much smoother server.

- **License:** Magnup is now free software: the server, apps, dashboard and website are **AGPL-3.0**;
  the bot and game SDKs **MIT**; the protocol and documentation **CC BY 4.0**. The name "Magnup" and
  its logo are outside the license. On the website [/en/license](/en/license) and a source code
  archive; in the app, the license and "Source code" under Settings → About; the same links at the
  bottom of the dashboard. New server setting `source_url`.
- **IRC:** irc.ayna.org (TLS 6697) is first among the suggested networks.
- **Roadmap** reorganised ([docs/YOL-HARITASI.md](docs/YOL-HARITASI.md), the Roadmap section on the site).
- **Bulk delete in channels:** the whole channel, the last N messages or X hours, one person's messages (here or in every channel), a date range. New role permission **Bulk delete messages** (administrators only by default); whether a line is left in the channel is a dashboard setting; files are deleted too; done in small batches so the server never stalls.
- **IRC client certificates (CertFP):** **Client certificate** in the network settings: generate
  (ECDSA P-256), import (PEM; the single `.pem` file of irssi/WeeChat/HexChat works) or remove;
  SHA-256 and SHA-512 fingerprints with copy buttons. The private key is kept in the keyring; the
  certificate is sent on TLS connections only. [Guide (Turkish)](docs/IRC-SERTIFIKA.md).
- **SASL EXTERNAL:** account login is now **None / Password / Certificate**; log in with the
  certificate without a NickServ password. SASL failures (902–908) are explained in Turkish; the
  connection continues without an account.
- **/oper with a certificate:** password-less `/oper name` works when a certificate is in use (a
  placeholder password is added for InspIRCd 3). "No O-lines for your host" (491) and 464 come with
  an explanation: your address and certificate fingerprint to add to the oper block.
- **Community games inside the Linux app:** the game page now opens in the game screen on the desktop
  too (WebKitGTK; as on Android). Only the game's own site loads in the view, other links open in the
  browser; a thin bar has back, reload and "Open in browser". The `.deb` package also installs
  `libwebkit2gtk-4.1-0`.
- **Passkey login without typing a username:** with the name field empty, "Log in with a passkey"
  shows the passkeys the phone or browser keeps for this server. In the dashboard, passkeys also
  appear in the name field's autofill list. New passkeys are made ready for this; logging in by name
  still works.
- **Screen sharing on Android, with the phone's sound:** you can share your screen from the phone in
  a voice room. On Android 10 and later, "With phone sound" also sends the sound of apps that allow it
  (video, games, music), on the same audio track as your microphone. Some apps (e.g. Netflix) do not
  allow it.
- **Lua scripts:** `magnup.on("message", f, {bots = true})` also delivers bots' channel messages
  (never the script's own bot's; at most two links in a bot chain, 20 bot messages a minute per
  conversation). New `magnup.on("dm", f)` event: only private messages to the script's own bot,
  answered privately with `m:reply`; never private messages between people or encrypted ones.
  The dashboard's test run tries private messages too.
- **Server smoothness:** "typing", poll votes and system lines no longer reach bots that may not
  read the channel. Message retention and disappearing-message deletions use time indexes, work
  in batches of 200 and release the database lock between batches (longest wait 4.8 s → 0.06 s).
  A message into a 2,000-member channel 372 → 1 ms, search 116 → 5 ms; the login payload is built
  off the request threads, letting go of the lock every few ms (wait 0.9 s → 0.03 s). Minute jobs never overlap; backups and script timers run on their
  own. Unread counts stop at 1000. Database schema 28 (indexes only). Details (Turkish):
  [PERFORMANS.md](docs/PERFORMANS.md).
- **Okey and 101 okey tournaments:** three formats with tables of four: **table knockout** (the
  best two of each table go on, a final table when four are left), **points league** (tables
  reshuffled every round, as few repeat table-mates as possible) and **Swiss tables** (players
  with similar points at one table). Placement points 3, 2, 1, 0; computer players take empty
  seats and the seats of those who do not come or withdraw. Round view with table cards in the
  app; entering a table's result in the dashboard.
- **Checkers (dama) clock and premove:** the chess time controls (new: 5+3, the default for
  dama); running out of time loses; a premove while the opponent thinks is played if legal.
- **101 okey table rules** (chosen when opening a table, off by default): partners, swapping the
  real tile for an okey on the table, rising opening bar (katlamalı), showing the indicator
  (−101). Computer players play them all.
- **Okey over several hands:** 2, 4, 6 or 8 hands; the deal rotates, the highest total wins.

## 2.0.0 — 2026-12-21

**Highlights:** server discovery, auto-moderation, role rewards and a welcome flow; pişti, batak,
King, 101 okey and checkers; tournaments; a bot store and Lua scripts; disappearing messages,
passkeys and message retention; one-click updates on the desktop; all addresses in English.

### App
- **Update notice (Linux):** a card in the lower left when a new version is out; "Update" downloads, verifies and
  installs the package and restarts the app. Can also be checked from Settings → About.
- IRC: scrolling up loads history older than 500 lines; `/oper name` (operator login without a
  password).
- A larger first window that fits the screen; the last size is remembered.
- **Retry** on a bot's "did not answer" line; a "Premove" label in chess; who resigned in replays;
  larger okey tools on phones.

### Addresses (decision 0048)
- Site: `/install`, `/download/`, `/protocol`, `/game-api`, `/encryption`, `/bots`, `/changelog`,
  `/privacy`. Server: `/setup`, `/dashboard`, `/invite/CODE`. Admin panel pages in English
  (`#overview`, `#users` …). **The old Turkish addresses are gone.**

### Community
- **Server discovery:** a central list on chat.magnup.com. Owners join from the **Discovery** page of
  the dashboard with a category, languages, tags and a short description; in the app, **Discover
  servers** (search, category, language, sort, Join, Report); on the site, [/en/servers](/en/servers).
- **Auto-moderation** (off by default): profanity filter, invite and advertising links, per-channel
  link ban, a waiting period for new members, mass mentions, repeated or burst messages, caps. Block,
  warn by private message, timed mute, notify moderators; exempt roles and channels.
- **Role rewards:** roles given automatically for message count, game rating, membership time or
  voice time.
- **Welcome flow:** rules, interest roles, an introductions channel, a welcome message.
- **Recurring events** (daily, weekly, monthly) and **message templates** (personal and server-wide,
  `/kalıp`).
- Voice: noise suppression, echo cancellation, automatic gain; sound with screen sharing in browsers.

### Games
- **Pişti** (2 players or 4 in partnerships, to 101/151), **Batak** (with bidding or spades as trump,
  alone or in partnerships, 4/8/12 hands), **King** (20 hands, 6 penalty contracts plus trump): rules
  enforced by the server, computer players, drawn cards, one shared card table, replays.
- **101 okey:** opening with runs or pairs, adding to melds, penalties, 1/3/5/7 hands, score sheet.
- **Dama (Turkish draughts):** compulsory maximum capture, flying kings, draw rules.
- **Tournaments:** single elimination, round robin and Swiss; tables open by themselves, no-shows
  forfeit, a prize role for the winner, an announcement in a channel. A **Tournaments** tab in the
  app, management in the dashboard.
- **Invite to a game** (profile card and member menu), a separate **spectator chat**, clearer voice
  controls and a speaking indicator at the table.

### Bots and developers
- **Bot store:** ready-made bots turned on with one click: Levels, News Feed (RSS/Atom), Announcement
  Scheduler, Giveaways and Draws, Moderation Helper, Counters and Statistics.
- **Community catalog:** developers submit their bots to the directory; owners install them after
  seeing the permissions (labelled "third party").
- **Lua scripts:** server owner only, sandboxed (memory, time and call limits). Docs:
  [/en/lua](/en/lua).
- **Bot permissions:** 11 scopes (reading messages can be limited per channel); a Permissions dialog
  in the dashboard.

### Security and privacy
- **Disappearing messages:** 5 minutes, 1 hour, 1 day or 1 week, in private chats and channels.
- **Passkeys:** passwordless login, or instead of the two-step code, in the web app, the dashboard and
  on Android.
- **Message retention:** a Retention page in the dashboard (forever by default; per-channel setting).
- An encrypted message that cannot be opened is requested again from the sender's device
  automatically; safety numbers can be verified by QR code on Android.

### Server
- Database schema 26 (upgraded automatically from 1.6; the update script takes a backup first).
- New configuration: `[directory]` (only for the central list), `[bots] allow_private_hosts`
  (development).

## 1.6.0 — 2026-12-20

**Highlights:** Discord-style `/` commands and bot commands; cards, buttons and menus in bot
messages; AzuraCast/Discord/Slack webhooks; Signal-style forward secrecy and encrypted files; an IRC
operator panel; new package names.

- **Commands:** a `/` menu, 20 built-in commands (dice, coin flip, poll, game, reminder, slow mode,
  clean-up, timed ban …); a Commands page in the panel.
- **Bots:** command registration, interactions, "only you can see this" replies, cards, buttons,
  select menus; Python and JavaScript libraries; developer guide in Turkish and English; tested
  example bots.
- **Webhooks:** AzuraCast "now playing" card (with cover art), Discord and Slack formats.
- **Encryption:** per-device X3DH + Double Ratchet, encrypted files/images/voice messages, encrypted
  history backup, safety numbers.
- **Games:** two-tier okey rack, chess premoves and arrows, backgammon undo/confirm, move lists in
  replays, drawn icons, community games inside the app on Android.
- **IRC:** `/oper`, an operator panel and commands.
- Live announcement banner, voice time statistics, an "Advanced" switch in the panel.
- Packages: `magnup_server`, `magnup_client`, `magnup_site`.

## 1.5.0 — 2026-12-20

**Highlights:** game alerts, server identity (logo, banner, colour), a rebuilt admin panel.

- A banner, sound and notification on any page when someone sits at your table, the game starts or
  it's your turn; a phone notification when the app is closed; a "your table is waiting" indicator.
- Server logo, banner, colour, description and welcome text (like Discord).
- Panel: overview with charts, user search/details/suspension, events, radio, announcements, files,
  backups, system and logs.

## 1.4.1 — 2026-12-20

- magnup.com rebuilt (TR+EN), phone setup wizard and empty-screen improvements, a detail checklist.
- Fix: events, radio and the inbox count were not read at login.

## 1.4.0 — 2026-12-20

**Highlights:** professional games.

- Realistic backgammon, chess and okey tables; a game room (chat, reactions, voice); game clocks;
  rating, rank and league; replays; a new lobby; a Games section in the panel.

## 1.3.0 — 2026-12-19

**Highlights:** home page, events, radio, games and end-to-end encryption.

- Home page and inbox; events (RSVPs); server radio.
- First games (backgammon, chess, okey) and the Game API for outside developers.
- Simulcast (video quality that follows the connection); profile pictures on IRC.
- End-to-end encryption for private messages; encrypted history on the device.

## 1.2.0 — 2026-12-19

- Accept/decline calls, call permission, blocking, profile pictures, channel write permissions,
  screen sharing, image viewer, reactions; an Android crash fixed.

## 1.1.0 — 2026-12-19

- Stable audio and video, a professional mobile interface, channel editing and trace-free deletion,
  an e-mail verification setting, default channels, a new-member tour.

## 1.0.0 — 2026-12-19

**First stable release.**

- Web client and Android app; phone notifications (push.magnup.com).
- Permissions and roles, channel categories, audit log, privacy tools (data export, account
  deletion), push-to-talk.
