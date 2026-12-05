// An embedded poster is not a second timeline. Keep v:0 selection compatible
// with both existing samplers, and reject ambiguous default stream selection.
export function workerVideoStream(metadata) {
  const videos = metadata.streams?.filter((s) => s.codec_type === 'video') || [];
  const moving = videos.filter((s) => s.disposition?.attached_pic !== 1);
  if (moving.length !== 1 || videos[0] !== moving[0])
    throw new Error('Video stream layout outside qualified worker coverage');
  const selected = moving[0];
  const pixels = (s) => s.width * s.height;
  if (
    videos.some(
      (s) =>
        !Number.isInteger(s.width) ||
        !Number.isInteger(s.height) ||
        s.width <= 0 ||
        s.height <= 0 ||
        pixels(s) > 35389440,
    )
  )
    throw new Error('Video dimensions outside qualified worker coverage');
  if (videos.slice(1).some((s) => pixels(s) >= pixels(selected) || s.disposition?.default === 1))
    throw new Error('Attached artwork makes automatic video selection ambiguous');
  return selected;
}

export function workerProbeMetadata({stdout, stderr}) {
  if (stderr.trim())
    throw new Error('Source probe reported media errors; source held for recovery');
  return JSON.parse(stdout);
}
