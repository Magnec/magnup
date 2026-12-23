# Help center

Answers to common questions about using Magnup. If you run a server, see the
[self-hosting guide](/en/self-hosting); if you are a developer, see the [protocol spec](/protocol). For
anything not covered here, write to {{c:email_general}} or open an issue on [GitHub]({{c:github}}/issues).

## Getting started

### How does Magnup work?

Magnup has no single centre. Each community has its own **server**, and the app connects to one or
more servers. Your account lives on the server you joined: two servers means two separate accounts.
They all show up in one window, in the server list on the left.

### Where do I get the app?

- **Linux:** the .deb package from the [download section](/#download) (Ubuntu, Debian, Linux Mint,
  Pop!_OS).
- **Android:** the APK from the download section (Android 8 or later). Coming to Google Play soon.
- **Windows:** coming to the Microsoft Store. Until then, use it in the browser.
- **Browser:** nothing to install, open [app.magnup.com](https://app.magnup.com). Every Magnup server
  also serves the web app at its own address.

### How do I join a server?

1. Press **Add server** in the app.
2. Type the server's address (e.g. `chat.magnup.com`), or pick a public server with **Discover
   servers**.
3. If you have no account, **Sign up**: username, e-mail and password. If the server only accepts
   sign-ups by invitation, also enter the **Invite code** you got from its owner.
4. Enter the verification code sent to your e-mail.

If you got an invite link, just open it: the server's web app opens with the invite code.

### The verification e-mail didn't arrive

- First, check your **spam folder**.
- Some mail providers hold back the first e-mail for a few minutes. The server then retries by itself
  after 1, 3, 6 and 10 minutes, so waiting a few minutes usually helps.
- If it still hasn't come, try signing in with your e-mail address; a new code is sent.
- If the server runs without e-mail, its admin approves your account.

### I forgot my password

Press **I forgot my password** on the sign-in screen; a reset code is sent to your e-mail. If you
turned on end-to-end encryption, resetting your password does not affect your encrypted messages: your
**recovery password** opens them.

## Messaging

### Channels and private messages

Channels are chat rooms everyone can see (or that open depending on your role); private messages are
between two people. Long-press a message (right-click on desktop) to reply, react, edit, pin, start a
thread or report it.

### Hiding and browsing channels

Every public channel on the server shows up in your list by itself, including new ones. Use **Hide
channel** in a channel's menu for the ones you don't want; it moves to the **Hidden channels** section at
the bottom and only notifies you when you're mentioned. **Mute channel** turns its notifications off. To
see all channels and join private ones, use **Browse channels** in the sidebar. On a phone, long-press a
channel for its menu.

### Saved messages

Save a message with the bookmark in its menu. With **Keep on all my devices** on, your saved messages show
up on every device; turn it off to keep them on this device only. End-to-end encrypted messages always stay
on the device you saved them on.

### Media and files

**Media and files** in the header of a channel or private chat shows the images, files and links shared
there in one place.

### Adding an event to your calendar

**Add to calendar** on an event card: on desktop and in the browser a .ics file downloads (open it with
your calendar app); on Android your calendar app opens with the event filled in.

### Commands

Type `/` in the message box to open the command menu. Some of them: `/dice`, `/poll`, `/game` (open a
game table), `/remind`, `/clear` (clear the screen), `/leave` (leave the channel). The commands of the
server's bots show up in the same menu.

### Search

Search covers every channel; Turkish letters don't matter (ı/i, ş/s). Press Ctrl+K to jump to any
window quickly.

### Inbox

The inbox has two tabs: **Messages** (private messages to you and messages that mention you) and
**Activity** (replies, reactions, event reminders). You can mark each row as read and mute a
conversation.

### Disappearing messages

In a private chat, or in a channel where allowed, you can have messages delete themselves after 5
minutes to 1 week. When the time is up the message and its files are deleted from the server too. It
cannot stop the other person from taking a screenshot.

## Voice and video

### Voice rooms

Click a voice channel to join the room. Turn on your camera or share your screen with the buttons at the
bottom. The frame around a person shows who is speaking.

### One-to-one calls

Use the phone or camera button at the top of a private chat. Choose who can call you in the **Who can
call me?** setting: everyone, only people you've talked to, or nobody.

### Connection quality and the small window

In a call, the icon next to each person shows the quality of their connection (good, medium, poor). On a
phone, if you switch to another app during a call, the video keeps playing in a small window.

### My voice doesn't get through, or there's an echo

- Make sure the browser or phone has permission to use the microphone.
- *Settings → Voice* has noise suppression, echo cancellation and automatic gain. With headphones you
  can turn echo cancellation off.
- For push-to-talk, pick a key in the same section.

### My network is restricted (work, school, hotel)

Magnup tries UDP first for voice and video; if it's blocked it falls back to TCP, and if that fails too,
to the TURN relay built into the server. You don't need to do anything. On a weak connection the video
quality drops automatically.

### Are calls recorded?

No. The server only relays audio and video to the people in the room; it doesn't decode, mix or record
them. Calls are not end-to-end encrypted, though, so you need to trust whoever runs the server.

## Notifications

### Android

Choose in *Settings → Phone → Notifications when the app is closed*:

- **Automatic:** Google services if available, otherwise UnifiedPush.
- **UnifiedPush:** with a distributor app such as ntfy, without Google.
- **Off:** only while the app is open.

Notifications **carry no content**: the phone is only woken up and fetches the message from the server
itself. If notifications don't arrive, make sure your phone's battery saver isn't restricting Magnup.

### Calls don't ring while the phone is locked

Calls to a closed app arrive through Google services or UnifiedPush. Make sure you allowed **full-screen
notifications** and that the battery saver isn't restricting Magnup. If you run your own server, its
notification settings must be set up.

### Desktop and Windows

In *Settings → Notifications* you set desktop notifications, sounds and **Do not disturb**. You can mute
a single channel or person. The Windows app also notifies you while it's closed, through the Windows
notification service.

## Privacy and encryption

### How do I turn on end-to-end encryption?

*Settings → Privacy and data → End-to-end encryption → Turn on encryption*. You choose a **recovery
password** (at least 10 characters). If the person you're talking to has turned encryption on too, your
private messages (text, files, images, voice messages) are encrypted on your devices and the server
can't read them.

**Don't lose** your recovery password: on a new device it is the only way to open your old encrypted
messages. Neither Magnup nor the server owner knows it or can reset it.

### What is a safety number?

A way to check that the person you're talking to really is them. Tap the encryption indicator in a
private chat and open the **Safety number**; compare it with the other person face to face or over
another channel, or scan the QR code. If it matches, nobody is in between.

### Encrypting a private channel

The manager of an invite-only channel uses **Turn on end-to-end encryption** in the channel menu. Once on,
it can't be turned off. A lock shows in the channel header; tap it to see who can't read yet and to
compare safety numbers with members. Newcomers read only messages sent after they joined; people who leave
can't read later ones. Polls, scheduled messages and bots don't work in an encrypted channel. Public
channels can't be encrypted.

### What isn't encrypted?

Public channels and channels without encryption, reactions, read receipts, who wrote to whom and when, and
voice and video calls are not end-to-end encrypted (the connection is still encrypted). Details are on the
[encryption page](/encryption).

### Blocking someone

Use **Block** on the person's profile card. People you block can't send you private messages or call
you. Use **Report** to send a message that breaks the rules to the moderators.

## Account and data

### Two-step sign-in and passkeys

Turn on **Two-step sign-in** (with an authenticator app) from the *My account* screen. With a
**passkey** you sign in without a password, using your fingerprint, face or screen lock; if two-step
sign-in is on, it also replaces the code. Passkeys only work on the server's own domain. They work on Android, in the browser and on Windows
(Windows Hello).

### Downloading my data

*My account → Download my data → Prepare*. Your profile, messages, private conversations and files are
put in one ZIP file; the download link is valid for 24 hours. You can do this once a day.

### Deleting my account

*My account → Delete your account*. Your account is deleted after 7 days; signing in before then
cancels it. If you tick the option to delete your channel messages too, everything you wrote in
channels and your files are deleted; otherwise your messages stay under the name "Deleted user". Each
server has its own account; deleting affects only that server.

### The app's language

The app uses your device's language (Turkish or English). To change it, go to *Settings → Language*.

### Theme and text size

With **Follow the system's light / dark mode** on in the theme settings, the app follows your device's dark
mode. **Text size** makes all text in the app bigger or smaller, on top of your device's own text size
setting.

## Games

Backgammon (tavla), chess, okey, 101 okey, Turkish draughts (dama), pişti, batak and King, plus
tic-tac-toe, rock-paper-scissors, dice and a quiz. Open a table in a channel, private chat or voice room
with the `/game` command or from the game room. The server referees every game, so nobody can cheat. You
have a separate rating per game; games against the computer don't change it. You can replay any
finished game move by move.

## Troubleshooting

### I can't connect

- When there's no connection, the bar at the top of the window shows the reason and the time until the
  next attempt. The **Connection log** in the server window shows step by step what happened (like IRC):
  address not found, timeout, certificate problem, login rejected and so on.
- Check the server's address (e.g. `chat.magnup.com`; `https://` in front is optional).
- See whether the official server has a problem on the [status page](/en/status).
- For another server, ask its owner.

### Updates

The Linux desktop app tells you when a new version is out and updates in one click. On Android, download
the new APK and install it over the old one; once on Google Play, the store will update it. The browser
app is always up to date.

### Reporting a bug

Open an issue on [GitHub]({{c:github}}/issues). Include the app's version (*Settings → About*), your
device and how the problem happened. Don't post security vulnerabilities publicly; report them to
{{c:email_security}}.
