#!/usr/bin/env bun
import {execFileSync} from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {ensureDir, loadEnv, parseArgs, projectRoot, requireArg} from './lib.mjs';
import {commandExists} from './command-utils.mjs';
import {
  resolveProvider,
  prepareProvider,
  createClient,
  resolveModel,
  structuredChatCompletion,
} from './ai-provider.mjs';

const usage = `
Usage:
  bun run transcribe -- --video input.mp4 --out captions.json [options]

Options:
  --provider ID           Transcription provider: auto, local-whispercpp, openai, youtube
  --model ID              OpenAI model. Default: whisper-1
  --local-model ID        whisper.cpp model alias or full path. Default: small.en
  --text-analysis-model ID OpenAI text model for transcript cleanup. Default: gpt-4.1-mini
  --disable-text-enhance  Skip transcript cleanup on top of the raw transcription
  --force-text-enhance    Require transcript cleanup if an AI provider API key is available
  --retries N             Retry transient OpenAI failures. Default: 5
  --audio-bitrate RATE    Temporary MP3 bitrate. Default: 48k
  --chunk-seconds N       Split longer audio into chunks. Default: 180
  --language LANG         Spoken language. Default: en
  --prompt TEXT           Prompt words for better transcription

Provider behavior:
  auto:
    1. local-whispercpp if whisper-cli is installed
    Remote transcription is disabled.
    3. youtube subtitle fallback if the file came from YouTube
`;

const DEFAULT_LOCAL_MODEL = 'small.en';
const DEFAULT_TEXT_ANALYSIS_MODEL = 'gpt-4.1-mini';
const LOCAL_MODEL_ROOT = path.join(projectRoot, 'models', 'whisper.cpp');
const LOCAL_MODEL_CATALOG = {
  'tiny.en': 'ggml-tiny.en.bin',
  'base.en': 'ggml-base.en.bin',
  'small.en': 'ggml-small.en.bin',
  'medium.en': 'ggml-medium.en.bin',
};

const args = parseArgs(process.argv.slice(2));
loadEnv();
if (args.help || args.h) {
  console.log(usage);
  process.exit(0);
}

const video = path.resolve(requireArg(args, 'video', usage));
const out = path.resolve(requireArg(args, 'out', usage));
const tempAudio = path.join(os.tmpdir(), `caption-audio-${Date.now()}.mp3`);
const tempWav = path.join(os.tmpdir(), `caption-audio-${Date.now()}.wav`);
const audioBitrate = String(args['audio-bitrate'] ?? '48k');
const language = String(args.language ?? 'en');
const prompt = args.prompt ? String(args.prompt) : undefined;
const requestedProvider = String(
  args.provider ?? process.env.TRANSCRIBE_PROVIDER ?? 'auto',
).toLowerCase();
const localModelSetting = String(
  args['local-model'] ?? process.env.WHISPER_CPP_MODEL ?? DEFAULT_LOCAL_MODEL,
);
const textAnalysisModel = String(
  args['text-analysis-model'] ??
    process.env.OPENAI_TEXT_ANALYSIS_MODEL ??
    DEFAULT_TEXT_ANALYSIS_MODEL,
);
const chunkAudioPaths = [];

const probeDurationSeconds = (audioPath) => {
  const output = execFileSync(
    'ffprobe',
    ['-v', 'error', '-show_entries', 'format=duration', '-of', 'default=nw=1:nk=1', audioPath],
    {encoding: 'utf8'},
  );

  return Number(output.trim());
};

const extractYoutubeId = (value) => {
  const text = String(value ?? '');

  try {
    const url = new URL(text);
    if (url.protocol !== 'http:' && url.protocol !== 'https:') return null;
    const hostname = url.hostname.toLowerCase().replace(/\.$/, '');
    if (hostname === 'youtu.be' || hostname === 'www.youtu.be') {
      return url.pathname.replace(/^\/+/, '').slice(0, 11);
    }
    if (hostname === 'youtube.com' || hostname.endsWith('.youtube.com')) {
      const id = url.searchParams.get('v');
      if (id) {
        return id.slice(0, 11);
      }
    }
    return null;
  } catch {
    // Not a URL; continue with filename heuristics.
  }

  const bracketMatch = text.match(/\[([A-Za-z0-9_-]{11})\]/);
  if (bracketMatch) {
    return bracketMatch[1];
  }

  const bareMatch = path.basename(text).match(/\b([A-Za-z0-9_-]{11})\b/);
  return bareMatch?.[1] ?? null;
};

const HTML_ENTITIES = new Map([
  ['amp', '&'],
  ['lt', '<'],
  ['gt', '>'],
  ['quot', '"'],
  ['#39', "'"],
]);

const decodeHtml = (value) =>
  String(value ?? '').replace(
    /&(amp|lt|gt|quot|#39);/g,
    (entity, name) => HTML_ENTITIES.get(name) ?? entity,
  );

const safeProviderErrorLabel = (error) => {
  const status = Number(error?.status ?? error?.response?.status ?? 0);
  if (Number.isInteger(status) && status >= 400 && status <= 599) {
    return `HTTP ${status}`;
  }
  switch (error?.code ?? error?.cause?.code) {
    case 'ECONNRESET':
      return 'connection reset';
    case 'ETIMEDOUT':
      return 'request timed out';
    case 'EAI_AGAIN':
      return 'temporary DNS failure';
    case 'ENOTFOUND':
      return 'host not found';
    default:
      return 'provider error';
  }
};

const parseTimestampSeconds = (value) => {
  const parts = String(value ?? '')
    .trim()
    .replace(',', '.')
    .split(':')
    .map(Number);
  if (parts.length !== 3 || parts.some((part) => !Number.isFinite(part))) {
    return 0;
  }

  return parts[0] * 3600 + parts[1] * 60 + parts[2];
};

const normalizeSubtitleToken = (value) =>
  decodeHtml(value)
    .replace(/<[^>]+>/g, ' ')
    .replace(/\s+/g, ' ')
    .replace(/^>>\s*/, '')
    .trim();

const parseYoutubeWordCaptions = (vttText) => {
  const lines = String(vttText ?? '').split(/\r?\n/);
  const captions = [];
  let cueStartSeconds = 0;
  let cueEndSeconds = 0;

  const pushCaption = (text, startSeconds, endSeconds) => {
    const cleanText = normalizeSubtitleToken(text);
    if (!cleanText || /^\[[^\]]+\]$/.test(cleanText)) {
      return;
    }

    const startMs = Math.max(0, Math.round(startSeconds * 1000));
    const endMs = Math.max(startMs + 1, Math.round(endSeconds * 1000));
    captions.push({
      text: cleanText,
      startMs,
      endMs,
      timestampMs: Math.round((startMs + endMs) / 2),
      confidence: null,
    });
  };

  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (!line) {
      continue;
    }

    const cueMatch = line.match(/^(\d{2}:\d{2}:\d{2}[.,]\d{3}) --> (\d{2}:\d{2}:\d{2}[.,]\d{3})/);
    if (cueMatch) {
      cueStartSeconds = parseTimestampSeconds(cueMatch[1]);
      cueEndSeconds = parseTimestampSeconds(cueMatch[2]);
      continue;
    }

    if (!line.includes('<c>')) {
      continue;
    }

    const matches = [...line.matchAll(/<(\d{2}:\d{2}:\d{2}[.,]\d{3})><c>(.*?)<\/c>/g)];
    if (matches.length === 0) {
      continue;
    }

    const leadingText = line.slice(0, matches[0].index ?? 0);
    if (normalizeSubtitleToken(leadingText)) {
      pushCaption(leadingText, cueStartSeconds, parseTimestampSeconds(matches[0][1]));
    }

    for (const [index, match] of matches.entries()) {
      const next = matches[index + 1];
      const startSeconds = parseTimestampSeconds(match[1]);
      const endSeconds = next ? parseTimestampSeconds(next[1]) : cueEndSeconds;
      pushCaption(match[2], startSeconds, endSeconds);
    }
  }

  return captions;
};

const transcribeFromYoutubeSubtitles = ({videoRef}) => {
  const youtubeId = extractYoutubeId(videoRef);
  if (!youtubeId) {
    return null;
  }

  const subtitleDir = fs.mkdtempSync(path.join(os.tmpdir(), 'clipcaption-subs-'));
  try {
    execFileSync(
      'yt-dlp',
      [
        '--skip-download',
        '--write-auto-sub',
        '--write-sub',
        '--sub-langs',
        'en.*,en',
        '--convert-subs',
        'vtt',
        '--output',
        path.join(subtitleDir, '%(id)s.%(ext)s'),
        `https://www.youtube.com/watch?v=${youtubeId}`,
      ],
      {stdio: 'ignore'},
    );

    const subtitlePath = fs
      .readdirSync(subtitleDir)
      .filter((file) => file.startsWith(`${youtubeId}.`) && file.endsWith('.vtt'))
      .sort((a, b) => {
        const aScore = a.includes('.en-orig.') ? 2 : a.includes('.en.') ? 1 : 0;
        const bScore = b.includes('.en-orig.') ? 2 : b.includes('.en.') ? 1 : 0;
        return bScore - aScore;
      })
      .map((file) => path.join(subtitleDir, file))[0];

    if (!subtitlePath || !fs.existsSync(subtitlePath)) {
      return null;
    }

    const captions = parseYoutubeWordCaptions(fs.readFileSync(subtitlePath, 'utf8'));
    if (captions.length === 0) {
      return null;
    }

    const text = captions
      .map((caption) => String(caption.text ?? '').trim())
      .join(' ')
      .replace(/\s+/g, ' ')
      .trim();

    return {
      provider: 'youtube',
      model: 'youtube-subtitles',
      captions,
      transcription: {
        source: 'youtube-subtitles',
        youtubeId,
        text,
        words: captions.map((caption) => ({
          word: String(caption.text ?? '').trim(),
          start: Number(caption.startMs ?? 0) / 1000,
          end: Number(caption.endMs ?? 0) / 1000,
        })),
        segments: [],
      },
    };
  } finally {
    fs.rmSync(subtitleDir, {recursive: true, force: true});
  }
};

const resolveLocalModelPath = (modelSetting) => {
  const explicitPath = path.isAbsolute(modelSetting)
    ? modelSetting
    : modelSetting.includes(path.sep)
      ? path.resolve(projectRoot, modelSetting)
      : null;

  if (explicitPath) {
    return {
      alias: path.basename(explicitPath),
      filePath: explicitPath,
      downloadable: false,
    };
  }

  const filename = LOCAL_MODEL_CATALOG[modelSetting];
  if (!filename) {
    throw new Error(
      `Unknown local whisper model "${modelSetting}". Use one of: ${Object.keys(LOCAL_MODEL_CATALOG).join(', ')}, or pass a direct model path.`,
    );
  }

  return {
    alias: modelSetting,
    filePath: path.join(LOCAL_MODEL_ROOT, filename),
    downloadable: true,
  };
};

const ensureLocalModel = ({alias, filePath, downloadable}) => {
  if (fs.existsSync(filePath)) {
    return filePath;
  }

  if (!downloadable) {
    throw new Error(`Local whisper model not found: ${filePath}`);
  }

  ensureDir(path.dirname(filePath));
  const url = `https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${path.basename(filePath)}?download=true`;
  console.log(`Downloading local whisper model ${alias}...`);
  execFileSync('curl', ['-L', url, '-o', filePath], {stdio: 'inherit'});
  return filePath;
};

const normalizeWhisperTokenText = (value) =>
  String(value ?? '')
    .replace(/\[_[A-Z0-9_]+\]/g, '')
    .replace(/\s+/g, ' ');

const parseWhisperCppCaptions = (jsonPath) => {
  const parsed = JSON.parse(fs.readFileSync(jsonPath, 'utf8'));
  const segments = Array.isArray(parsed.transcription) ? parsed.transcription : [];
  const captions = [];
  const words = [];

  let current = null;
  const flush = () => {
    if (!current || !current.text.trim()) {
      return;
    }

    captions.push({
      text: current.text.trim(),
      startMs: current.startMs,
      endMs: Math.max(current.startMs + 1, current.endMs),
      timestampMs: Math.round((current.startMs + current.endMs) / 2),
      confidence:
        current.confidenceValues.length > 0
          ? Number(
              (
                current.confidenceValues.reduce((sum, value) => sum + value, 0) /
                current.confidenceValues.length
              ).toFixed(4),
            )
          : null,
    });
  };

  for (const segment of segments) {
    const tokens = Array.isArray(segment.tokens) ? segment.tokens : [];
    for (const token of tokens) {
      const rawText = normalizeWhisperTokenText(token.text);
      const trimmed = rawText.trim();
      if (!trimmed) {
        continue;
      }

      const startMs = Number(token.offsets?.from ?? 0);
      const endMs = Number(token.offsets?.to ?? startMs + 1);
      const confidence = Number(token.p ?? 0);
      const startsNewWord = /^\s/.test(rawText) || current === null;
      const looksLikeWord = /[A-Za-z0-9$]/.test(trimmed);

      if (startsNewWord && looksLikeWord) {
        flush();
        current = {
          text: trimmed,
          startMs,
          endMs,
          confidenceValues: Number.isFinite(confidence) ? [confidence] : [],
        };
      } else if (current) {
        current.text += trimmed;
        current.endMs = endMs;
        if (Number.isFinite(confidence)) {
          current.confidenceValues.push(confidence);
        }
      } else {
        current = {
          text: trimmed,
          startMs,
          endMs,
          confidenceValues: Number.isFinite(confidence) ? [confidence] : [],
        };
      }
    }
  }

  flush();

  for (const caption of captions) {
    words.push({
      word: caption.text,
      start: Number(caption.startMs) / 1000,
      end: Number(caption.endMs) / 1000,
      confidence: caption.confidence,
    });
  }

  const text = captions
    .map((caption) => caption.text)
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim();

  return {
    raw: parsed,
    captions,
    transcription: {
      source: 'whispercpp',
      text,
      words,
      segments: segments.map((segment) => ({
        start: Number(segment.offsets?.from ?? 0) / 1000,
        end: Number(segment.offsets?.to ?? 0) / 1000,
        text: String(segment.text ?? '').trim(),
      })),
    },
  };
};

const transcribeAudioWithWhisperCpp = async () => {
  if (!commandExists('whisper-cli')) {
    throw new Error('whisper-cli is not installed. Install whisper-cpp first.');
  }

  const modelInfo = resolveLocalModelPath(localModelSetting);
  const modelPath = ensureLocalModel(modelInfo);
  execFileSync(
    'ffmpeg',
    [
      '-hide_banner',
      '-loglevel',
      'error',
      '-y',
      '-i',
      video,
      '-vn',
      '-ar',
      '16000',
      '-ac',
      '1',
      tempWav,
    ],
    {stdio: 'inherit'},
  );

  const jsonStem = path.join(os.tmpdir(), `clipcaption-whispercpp-${Date.now()}`);
  const cliArgs = ['-m', modelPath, '-f', tempWav, '-l', language, '-ojf', '-of', jsonStem, '-np'];

  if (prompt) {
    cliArgs.push('--prompt', prompt);
  }

  console.log(`Transcribing with local whisper.cpp (${modelInfo.alias})...`);
  execFileSync('whisper-cli', cliArgs, {stdio: 'inherit'});
  const jsonPath = `${jsonStem}.json`;
  const parsed = parseWhisperCppCaptions(jsonPath);
  fs.rmSync(jsonPath, {force: true});

  return {
    provider: 'local-whispercpp',
    model: modelInfo.alias,
    captions: parsed.captions,
    transcription: {
      ...parsed.transcription,
      raw: parsed.raw,
    },
  };
};

const countWords = (value) =>
  String(value ?? '')
    .trim()
    .split(/\s+/)
    .filter(Boolean).length;

const batchItems = (items, batchSize) => {
  const batches = [];
  for (let index = 0; index < items.length; index += batchSize) {
    batches.push(items.slice(index, index + batchSize));
  }
  return batches;
};

const buildTextEnhancementChunks = (captions) => {
  const chunks = [];
  let current = null;

  const flush = () => {
    if (!current || !current.rawText.trim()) {
      return;
    }

    chunks.push({
      index: chunks.length,
      startSeconds: Number((current.startMs / 1000).toFixed(3)),
      endSeconds: Number((current.endMs / 1000).toFixed(3)),
      rawText: current.rawText.trim(),
    });
    current = null;
  };

  for (const caption of captions) {
    const text = String(caption.text ?? '').trim();
    if (!text) {
      continue;
    }

    if (!current) {
      current = {
        startMs: Number(caption.startMs ?? 0),
        endMs: Number(caption.endMs ?? caption.startMs ?? 0),
        rawText: text,
      };
      continue;
    }

    const nextText = `${current.rawText} ${text}`.replace(/\s+/g, ' ').trim();
    const nextEndMs = Number(caption.endMs ?? current.endMs);
    const durationSeconds = (nextEndMs - current.startMs) / 1000;
    const wordCount = countWords(nextText);

    if (durationSeconds > 18 || wordCount > 42 || nextText.length > 260) {
      flush();
      current = {
        startMs: Number(caption.startMs ?? 0),
        endMs: Number(caption.endMs ?? caption.startMs ?? 0),
        rawText: text,
      };
      continue;
    }

    current.rawText = nextText;
    current.endMs = nextEndMs;
  }

  flush();
  return chunks;
};

const buildTranscriptCleanupInput = (chunks) =>
  chunks
    .map(
      (chunk) =>
        `[${chunk.index}] ${chunk.startSeconds.toFixed(1)}-${chunk.endSeconds.toFixed(1)}s :: ${chunk.rawText}`,
    )
    .join('\n');

const enhanceTranscriptText = async ({captions, provider}) => {
  const resolved = await prepareProvider(resolveProvider());
  if (!resolved.config) {
    throw new Error(
      'Installed local Ollama is required for transcript text enhancement.',
    );
  }

  const chunks = buildTextEnhancementChunks(captions);
  if (chunks.length === 0) {
    return {
      attempted: true,
      enabled: false,
      model: textAnalysisModel,
      sourceProvider: provider,
      reason: 'no_chunks',
      chunkCount: 0,
      changeCount: 0,
      correctedText: '',
      chunks: [],
    };
  }

  const client = createClient(resolved, {maxRetries: 1});
  const enhancementModel = resolveModel({
    resolved,
    model: textAnalysisModel,
  });
  const correctedByIndex = new Map();

  const jsonExample = `{
  "chunks": [
    {"index": 0, "text": "corrected transcript text here"}
  ]
}`;

  const systemPrompt =
    'You clean up raw speech-to-text transcript chunks for downstream editorial analysis. Keep the same order, meaning, and near-literal wording. Fix only obvious ASR mistakes, casing, punctuation, and proper nouns strongly implied by context. Do not summarize. Do not embellish. Do not add facts. Return one corrected text string per chunk index.';

  for (const batch of batchItems(chunks, 12)) {
    const parsed = await structuredChatCompletion(client, {
      model: enhancementModel,
      systemPrompt: `${systemPrompt}\n\nReturn ONLY a valid JSON object with this exact structure:\n${jsonExample}`,
      userPrompt: `Transcription source: ${provider}
Language: ${language}
Context hints: ${prompt ?? 'none'}

Return corrected text for each chunk index below.

${buildTranscriptCleanupInput(batch)}`,
      temperature: 0.3,
    });

    for (const item of parsed.chunks ?? []) {
      correctedByIndex.set(Number(item.index), String(item.text ?? '').trim());
    }
  }

  const normalizedChunks = chunks.map((chunk) => {
    const correctedText = correctedByIndex.get(chunk.index) ?? chunk.rawText;
    return {
      ...chunk,
      correctedText,
    };
  });

  const changeCount = normalizedChunks.filter(
    (chunk) =>
      chunk.correctedText.replace(/\s+/g, ' ').trim() !== chunk.rawText.replace(/\s+/g, ' ').trim(),
  ).length;

  return {
    attempted: true,
    enabled: true,
    model: enhancementModel,
    sourceProvider: provider,
    chunkCount: normalizedChunks.length,
    changeCount,
    correctedText: normalizedChunks
      .map((chunk) => chunk.correctedText)
      .join(' ')
      .trim(),
    chunks: normalizedChunks,
  };
};

const resolveAutoProvider=()=>{
  if(commandExists('whisper-cli'))return 'local-whispercpp';
  throw new Error('Install local whisper.cpp. Remote transcription is disabled.');
};

const writeOutput = ({
  provider,
  model,
  captions,
  transcription,
  metadata = {},
  analysis = null,
}) => {
  fs.writeFileSync(
    out,
    JSON.stringify(
      {
        captions,
        transcription,
        ...(analysis ? {analysis} : {}),
        metadata: {
          provider,
          model,
          createdAt: new Date().toISOString(),
          ...metadata,
        },
      },
      null,
      2,
    ),
  );
  console.log(`Wrote ${captions.length} caption tokens to ${out}`);
  console.log(`Transcription source: ${provider}${model ? ` (${model})` : ''}`);
};

ensureDir(path.dirname(out));

try {
  execFileSync(
    'ffmpeg',
    [
      '-hide_banner',
      '-loglevel',
      'error',
      '-y',
      '-i',
      video,
      '-vn',
      '-acodec',
      'libmp3lame',
      '-b:a',
      audioBitrate,
      '-ar',
      '16000',
      '-ac',
      '1',
      tempAudio,
    ],
    {stdio: 'inherit'},
  );

  const audioSizeMb = fs.statSync(tempAudio).size / 1024 / 1024;
  const audioDurationSeconds = probeDurationSeconds(tempAudio);
  console.log(
    `Prepared transcription audio: ${audioSizeMb.toFixed(1)} MB, ${audioDurationSeconds.toFixed(1)}s (${audioBitrate}, mono, 16kHz)`,
  );

  const provider = requestedProvider === 'auto' ? resolveAutoProvider() : requestedProvider;

  let result;
  let metadata = {audioDurationSeconds};

  if (provider === 'local-whispercpp') {
    result = await transcribeAudioWithWhisperCpp();
  } else if (provider === 'youtube') {
    result = transcribeFromYoutubeSubtitles({videoRef: video});
    if (!result) {
      throw new Error('YouTube subtitle fallback was requested, but no subtitles were available.');
    }
  } else {
    throw new Error(`Unsupported transcription provider: ${provider}`);
  }

  let analysis = null;
  const aiProviderAvailable = Boolean(resolveProvider().config);
  const wantsTextEnhancement =
    Boolean(args['force-text-enhance']) ||
    (!args['disable-text-enhance'] && aiProviderAvailable);

  if (args['force-text-enhance'] && !aiProviderAvailable) {
    throw new Error(
      'Installed local Ollama is required when --force-text-enhance is used.',
    );
  }

  if (wantsTextEnhancement) {
    try {
      console.log(`Cleaning transcript text with local Ollama (${textAnalysisModel})...`);
      analysis = {
        textEnhancement: await enhanceTranscriptText({
          captions: result.captions,
          provider: result.provider,
        }),
      };
    } catch (error) {
      if (args['force-text-enhance']) {
        throw error;
      }
      console.warn(
        `Transcript text cleanup failed with ${safeProviderErrorLabel(error)}. Continuing with raw transcription.`,
      );
      analysis = {
        textEnhancement: {
          attempted: true,
          enabled: false,
          model: textAnalysisModel,
          sourceProvider: result.provider,
          reason: 'error',
          error: safeProviderErrorLabel(error),
        },
      };
    }
  }

  writeOutput({
    provider: result.provider,
    model: result.model,
    captions: result.captions,
    transcription: result.transcription,
    metadata,
    analysis,
  });
  // NOTE: no process.exit here — returning normally lets the finally block
  // below clean up temp audio, and the script already exits 0 on success.
} catch (error) {
  console.error(`Transcription failed: ${safeProviderErrorLabel(error)}.`);
  process.exitCode = 1;
} finally {
  fs.rmSync(tempAudio, {force: true});
  fs.rmSync(tempWav, {force: true});
  for (const chunkPath of chunkAudioPaths) {
    fs.rmSync(chunkPath, {force: true});
  }
}
