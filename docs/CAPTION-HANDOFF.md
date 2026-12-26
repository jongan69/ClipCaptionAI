# Clip and subtitle handoff

Export a recording's approved selects with matching captions from the local
workbench or CLI.

```sh
clipcaptionai-native --export-selects project.json review-folder source.srt
```

The new folder contains playable MP4s, any matching clip-relative SRT files,
`selects.json`, and `caption-handoff.html`. Transfer the folder as a unit.
If zipped for transfer, extract it before opening its files.

Open `caption-handoff.html` in a browser that runs local HTML. Choose an
exported MP4 and its matching SRT from the same folder. Play the clip to check
timing with captions where the browser supports video text tracks, edit the
cue text or timecodes, and save a new `-edited.srt`. The
page uses the selected files locally and needs no account or server. If the
phone opens HTML through a file preview that disables scripts, the MP4 and
SRT remain usable as separate files in compatible video and subtitle editors.

This workflow edits subtitles. The clips contain the already selected
ranges, so changing cut boundaries outside those ranges still requires
the original source and project. The optional source SRT must use source
timecodes, and exported SRT files start at the relevant clip's zero point.
