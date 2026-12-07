// Product capabilities, not deployment state or authorization. Start disconnected for
// every workspace and never infer a live connection from a platform capability.
const source = (id, label, mode, connector, maturity) =>
  Object.freeze({id, label, mode, connector, maturity});

export const sourceCapabilities = Object.freeze([
  source('sony-creators-cloud', 'Sony Creators’ Cloud', 'automatic-folder', 'local-agent', 'pilot'),
  source('apple-photos', 'Apple Photos / iCloud Photos', 'selected-items', 'local-agent', 'pilot'),
  source('google-photos', 'Google Photos', 'selected-items', 'oauth-picker', 'planned'),
  source('google-drive', 'Google Drive', 'automatic-folder', 'oauth-folder', 'planned'),
  source('icloud-drive', 'iCloud Drive', 'automatic-folder', 'local-agent', 'planned'),
  source('camera-card', 'Camera or SD card', 'on-connect', 'local-agent', 'video-supported'),
  source('watched-folder', 'Watched folder', 'automatic-folder', 'local-agent', 'planned'),
]);

export function sourcePickerView() {
  return sourceCapabilities.map((row) => ({
    ...row,
    connection: 'not-linked',
    ingestEnabled: false,
  }));
}
