# Cohere Transcribe Arabic

Meetily can use `CohereLabs/cohere-transcribe-arabic-07-2026` through a local
vLLM OpenAI-compatible transcription server. Audio stays on the configured
infrastructure; the default endpoint binds only to `127.0.0.1`.

## Requirements

- An NVIDIA GPU supported by vLLM and the NVIDIA Container Toolkit
- Docker with Compose support
- A Hugging Face account with the model access terms accepted
- A Hugging Face read token (`HF_TOKEN`)

The model is gated. Accept its terms at:

<https://huggingface.co/CohereLabs/cohere-transcribe-arabic-07-2026>

## Start the local server

From the repository root:

```powershell
Copy-Item .env.cohere.example .env.cohere
```

Edit `.env.cohere`, replace `hf_replace_me`, then start vLLM:

```powershell
docker compose --env-file .env.cohere -f docker-compose.cohere-transcribe.yml up -d
docker compose --env-file .env.cohere -f docker-compose.cohere-transcribe.yml logs -f
```

The first start downloads the approximately 2-billion-parameter model and can
take several minutes. Compose also builds a small image layer that installs
vLLM's audio extras and `librosa`, as required by the model. Do not commit
`.env.cohere`; it is ignored by Git.

`HF_TOKEN` belongs to the inference host, not the Meetily desktop app. Meetily
never receives or stores this token. This prevents a gated-model credential from
being copied to every desktop client. The app stores only the vLLM server API key
used to authenticate transcription requests.

## Configure Meetily

1. Open **Settings > Transcription Models**.
2. Select **Cohere Transcribe Arabic (Local vLLM)**.
3. Keep the endpoint as `http://127.0.0.1:8000/v1`.
4. Enter the server API key from `VLLM_API_KEY` (default: `meetily-local`).
5. Select **Test connection**, then **Use Cohere Arabic**.

When Meetily's language is set to **Auto**, this provider deliberately sends
`language=ar`, because the model does not perform automatic language detection.
English (`en`) is also supported. Other language selections are rejected before
inference.

## Behavior and limitations

- Meetily's VAD filters silence before requests, reducing hallucinations on
  non-speech audio.
- Meetily supplies segment timing. The Cohere model itself does not produce
  timestamps or speaker diarization.
- Live meetings, imported audio, and retranscription use the same provider.
- A non-loopback endpoint is supported only over HTTPS. Meeting audio and the
  vLLM API key are rejected over plaintext remote HTTP connections.
- The included vLLM container requires NVIDIA CUDA on Linux. Windows and Apple
  Silicon builds of Meetily connect to that inference host over the configured
  endpoint; they do not run this vLLM model inside the desktop process.

## Stop the server

```powershell
docker compose --env-file .env.cohere -f docker-compose.cohere-transcribe.yml down
```
