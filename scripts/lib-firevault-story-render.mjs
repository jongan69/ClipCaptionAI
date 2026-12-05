import path from 'node:path';
import {mkdir, writeFile, rm, statfs} from 'node:fs/promises';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {renderWithProgress, probe} from './lib-firevault-media.mjs';
const exec = promisify(execFile);
export async function assembleStory({
  directory,
  id,
  segments,
  onProgress,
  render = renderWithProgress,
}) {
  const capacity = await statfs(directory);
  if (capacity.bavail * capacity.bsize < 10 * 1024 ** 3)
    throw new Error('Less than 10 GiB free for story assembly');
  const work = path.join(directory, id + '-assembly');
  await mkdir(work, {recursive: false});
  const output = path.join(directory, id + '.mp4');
  let succeeded = false;
  try {
    for (const [index, segment] of segments.entries()) {
      const {stdout} = await exec(
        'ffprobe',
        ['-v', 'error', '-show_entries', 'stream=codec_type', '-of', 'json', segment.file],
        {timeout: 30000},
      );
      const audio = JSON.parse(stdout).streams.some((s) => s.codec_type === 'audio');
      const args = [
        '-nostdin',
        '-v',
        'error',
        '-n',
        '-threads',
        '1',
        '-filter_threads',
        '1',
        '-i',
        segment.file,
        ...(!audio ? ['-f', 'lavfi', '-i', 'anullsrc=r=48000:cl=stereo'] : []),
        '-map',
        '0:v:0',
        '-map',
        audio ? '0:a:0' : '1:a:0',
        '-vf',
        'scale=1280:720:force_original_aspect_ratio=decrease:force_divisible_by=2,pad=1280:720:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p',
        '-c:v',
        'libx264',
        '-preset',
        'veryfast',
        '-crf',
        '20',
        '-threads',
        '1',
        '-c:a',
        'aac',
        '-ar',
        '48000',
        '-ac',
        '2',
        '-t',
        String(segment.duration),
        '-movflags',
        '+faststart',
        path.join(work, `${index}.mp4`),
      ];
      await render('ffmpeg', args, {
        timeout: 900000,
        onProgress: (seconds) =>
          onProgress?.(Math.min(90, ((index + seconds / segment.duration) / segments.length) * 90)),
      });
    }
    await writeFile(
      path.join(work, 'concat.txt'),
      segments.map((_, i) => `file '${i}.mp4'`).join('\n'),
    );
    await render(
      'ffmpeg',
      [
        '-nostdin',
        '-v',
        'error',
        '-n',
        '-f',
        'concat',
        '-safe',
        '1',
        '-i',
        path.join(work, 'concat.txt'),
        '-c',
        'copy',
        '-movflags',
        '+faststart',
        output,
      ],
      {timeout: 120000},
    );
    const expected = segments.reduce((sum, s) => sum + s.duration, 0);
    if (Math.abs((await probe(output)) - expected) > 1)
      throw new Error('Story duration validation failed');
    await exec('ffmpeg', ['-v', 'error', '-threads', '1', '-i', output, '-f', 'null', '-'], {
      timeout: 900000,
      maxBuffer: 1024 * 1024,
    });
    succeeded = true;
    return output;
  } finally {
    await rm(work, {recursive: true, force: true});
    if (!succeeded) await rm(output, {force: true});
  }
}
