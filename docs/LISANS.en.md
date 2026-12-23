# Magnup license

Magnup is **free software**. You may use, study, change and share its code. The one condition:
modified versions must stay open in the same way.

## Which part, which license

| Part | License |
|---|---|
| Server (`magnupd`), apps (Linux, Android, web), admin dashboard, website | **GNU AGPL 3.0** or any later version |
| Bot and game SDKs (`magnup.js`, `magnup.py`, `magnup-oyun.js`) | **MIT** |
| Protocol specification and documentation | **CC BY 4.0** |
| Fonts (Manrope, Inter, JetBrains Mono) | SIL OFL 1.1 |

## What it means

- **You can run your own server.** Running Magnup unmodified asks nothing of you.
- **If you change it, you share it.** If you distribute a modified Magnup, or run it for others over
  a network (your own chat server, for example), you must offer the modified source code to your
  users under the same license. Point the `source_url` setting in the server configuration at your
  source; the dashboard and the apps show their "Source code" link from it.
- **Your bots and games are yours.** The SDKs are MIT and bots talk to the server over the network.
  Publish your own bots and games under any license you like, even closed.
- **No warranty.** The software is provided as is.

## Trademark

Magnup's code is owned by Magnec and Ümit Altun and is open under the licenses above. The name
"Magnup" and its logo are **registered trademarks of Magnec; all rights reserved**, and are not
covered by the license. Publish modified versions under
another name and logo. You may use the name to distribute unmodified Magnup or to say a product
is "compatible with Magnup".

## Android and Google libraries

The Android app uses Firebase Cloud Messaging for notifications and ML Kit to scan QR codes. These
are closed-source libraries from Google. The license carries an additional permission under section 7
of the AGPL: Magnup may be combined with these libraries and distributed; Magnup's own code stays AGPL.

## Source code {#source}

The source code is on GitHub: **[github.com/Magnec/magnup](https://github.com/Magnec/magnup)**. Archive of the latest release: **[magnup_source.tar.gz](/download/magnup_source.tar.gz)**. It
contains the server, the apps, the dashboard, the website, the SDKs, the documentation and the
license texts (`LICENSE`, `LISANSLAR.md`). Dependency licenses are listed in `docs/UCUNCU-TARAF.md`.
The file's SHA-256 is in [/download/versions.json](/download/versions.json).

Questions: dev@magnup.com
