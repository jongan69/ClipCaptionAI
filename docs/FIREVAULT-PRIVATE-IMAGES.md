# Private FireVault Images

The Windows or Mac import interface is a file drop, not the video ingest or
worker API. On the active serving archive volume put original files into:

    FireVault/Images/example-episode/episode-000001-reaction.jpg

Use one lower-case ASCII slug directory per collection. Use ASCII filenames
with letters, numbers, dots, hyphens or underscores, ending in .jpg, .jpeg or
.png. Max original image size is 25 MiB. Copy into that collection with a
temporary name then rename atomically after byte verification; no index-job
is required. A manifest can stay beside, not inside the collection. Files
do not enter video search, AI processing, VM mirroring or publication.

The application reads the serving process's `--root`, not a guessed drive.
Enable with operator-supplied `FIREVAULT_IMAGES_PASSWORD` (24+ characters,
private configuration only). Sign in as `firevault` at `/images/` with a
credential shared only through a secure account path. Do not use an existing
password, commit a secret, publish this service, or set CORS wildcard. The
route refuses non-loopback cleartext; remote use must go through a private
HTTPS listener (or trusted loopback HTTPS proxy setting X-Forwarded-Proto).
The collection index, image bytes and downloads all require credentials and
use private no-store. Normal FireVault LAN endpoints do not create authority
to make images public. For an inactive server/operator, the album may be
staged on the canonical **archive** pending a safe restart.
