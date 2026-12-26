# ClipCaptionAI Companion for Android

This development app scans the Windows or Mac desktop's QR and uses a
certificate-pinned local HTTPS connection to receive an editable timeline and
verified MP4 previews. Trim and reorder the clips, correct captions, and
return the edited project to the desktop. The app retains a single draft in
memory and its verified previews in private temporary storage.

## Build and try

Open this directory in Android Studio with Android SDK 35 installed, or run
`gradle :app:assembleDebug` with Gradle 8.11.1 and JDK 17 or later. The minimum
phone OS is Android 7.0. Camera access is requested by the local scanner. If the camera is unavailable, choose **Open QR image** to decode a saved
screenshot locally, or paste the private terminal invitation. Keep the QR
image private until the desktop session ends.

Keep the desktop and phone on the same private Wi-Fi. In the desktop
**Companion** panel, prepare a timeline of up to two minutes, enter the
desktop's private IPv4 address, and select **Show pairing QR**. Scan and
confirm the desktop address, then download the clips. Review the previews,
apply a trim, change the ordering or caption text and select **Return edited
timeline**. The desktop saves the accepted result as a new project snapshot. If the nearby session
ends before the return, choose **Save editable return file**. Open that JSON
from the desktop Companion panel while the original project revision is
still available.

The scanner uses [ZXing Android Embedded](https://github.com/journeyapps/zxing-android-embedded)
under Apache 2.0. Film playback uses Android's VideoView. A physical Android
build still needs camera, Wi-Fi, playback and edited-return qualification.
