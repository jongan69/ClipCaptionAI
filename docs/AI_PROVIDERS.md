# Local AI providers

The [native workbench](NATIVE-LONG-RECORDING-WORKBENCH.md) transcribes with
whisper.cpp after the user confirms local runtime and model setup. Inference
runs locally. The browser editor trims and exports one MP4 through the local
Rust server.

## CLI transcription and text analysis

- Install `whisper-cli` and an appropriate local model for speech. Choose it
  with `--local-model` or `WHISPER_CPP_MODEL`. The default alias is `small.en`.
  The CLI supports `local-whispercpp` and `youtube` via `--provider` or
  `TRANSCRIBE_PROVIDER`. Auto mode prefers whisper.cpp and can use existing
  subtitles for eligible YouTube sources.
- Optional transcript cleanup uses locally installed Ollama and `qwen3:4b`.
  Install the model before running the command. The CLI connects to Ollama on
  loopback and can start its local service if necessary. Set
  `CCA_DISABLE_OLLAMA=1` to skip automatic Ollama selection, or pass
  `--disable-text-enhance` to skip transcript cleanup.
- Historical narration and media-generation commands support dry runs.
  Remote AI inference and generation are disabled. Previously generated
  assets remain usable.

```sh
bun run transcribe -- --video recording.mp4 --out captions.json --provider local-whispercpp
```
