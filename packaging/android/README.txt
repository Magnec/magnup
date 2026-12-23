Magnup Android packages
=======================

The APKs and the AAB in this folder are signed with a temporary key. Sign them
with your own key before distributing them:

    sudo apt install openjdk-17-jdk-headless zip     (once)
    ./sign.sh

The signed files are written to the signed/ folder. If there is no key, the
script creates it as ~/.magnup/magnup-upload.jks (a key made by older versions,
~/.magnup/magnup-yukleme.jks, is used as it is). Back up the key and its password.

apksigner.jar comes from the Android SDK Build-Tools (Apache License 2.0, see
NOTICE-apksigner.txt).

Details: docs/ANDROID.md in the magnup repository
