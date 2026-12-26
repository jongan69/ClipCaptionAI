# ClipCaptionAI Companion for iOS

This initial native editor receives the desktop's QR-paired timeline, verifies
its preview media, lets you trim and reorder clips and correct timed caption
text, and returns a new editable revision. It uses SwiftUI, AVPlayer and
VisionKit. The desktop retains the original media and makes the final project
save. The transfer requires the two devices to be on the same private Wi-Fi.

## Build the development app

On a Mac with Xcode and XcodeGen 2.43 or later, run from this folder:

```sh
xcodegen generate
open ClipCaptionCompanion.xcodeproj
```

Select a signing team and run on an iPhone with iOS 17 or later. QR scanning
also requires a device that supports VisionKit data scanning and camera
permission. If the scanner is unavailable, paste a private invitation printed
by the desktop CLI. Allow Local Network access when the phone first connects.
The app verifies the certificate in the scanned invitation and does not
follow redirects.

## Verify the round trip

1. On the desktop, open a project with two clips whose assembled length is
   exactly 120 seconds. Include a timed caption word in one clip.
2. Open **Companion**, enter the desktop Wi-Fi IPv4 address, and show the
   pairing QR. Scan it on the iPhone and confirm the displayed desktop address.
3. Play the received previews, move a clip, trim it and correct a caption
   word. Return the timeline. Check that the desktop opens a new snapshot with
   the revised order, range and caption while retaining original media
   identity. If the nearby connection closes, use **Save editable return file**
   and apply the JSON to the original desktop revision. Repeat after denying a permission and with a stopped session.
4. Repeat with WAN disconnected and both devices still on the same Wi-Fi.

The preview uses phone-sized copies. Use the returned native desktop project
for full-quality finishing. The app currently holds one received timeline in
temporary storage during editing. Physical-device behavior, native packaging
and Android remain separate verification and implementation work.

- [Apple VisionKit scanner](https://developer.apple.com/documentation/visionkit/datascannerviewcontroller)
- [Apple local networking configuration](https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsallowslocalnetworking)
