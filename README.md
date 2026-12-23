# HEINJI?!

A small, fast research and fact-checking chat. Rust server, no JavaScript dependencies.

## Run

1. Set `GEMINI_API_KEY` as an environment variable, or copy `.env.example` to `.env` and add it there.
2. Double-click `start.bat`. It builds the app if needed and opens http://localhost:7878.

## How it finds evidence

- It asks `gemini-2.5-flash` first. If Google doesn't offer that model to your key, it switches to `gemini-3.5-flash-lite`. Set `GEMINI_MODEL` to choose another.
- It uses Google Search through Gemini. If your key has no quota for that, it searches these free sources instead, and tries Google again after an hour:

  | Source | Used for |
  |---|---|
  | Wikipedia | General knowledge |
  | Europe PMC | Medical and life science papers. Retracted papers are left out and preprints are labelled |
  | DOAJ | Papers in any subject, from vetted open access journals |
  | ERIC | Peer-reviewed education research (US Department of Education) |
  | MedlinePlus | Health topics (US National Library of Medicine) |
  | World Bank | Official country statistics |

- Wikipedia allows about 10 requests a minute (roughly 3 questions). Set `CONTACT` in `.env` to an email or web page of yours to raise that to 200.
- The line under each answer names the model and search that were used.

Your API key stays on the server and is only sent to Google. Chats are kept in your browser until you delete them.

Fonts (Shrikhand, Anek) are under the SIL Open Font License and icons (Phosphor) under the MIT License. The licence files are in `ui`.

## API for other services

Set `HEINJI_API_KEY` in `.env`, restart, then send:

```
POST /v1/ask
Authorization: Bearer <HEINJI_API_KEY>
Content-Type: application/json

{"question": "Lightning never strikes the same place twice.", "mode": "check"}
```

`mode` is `check` (default) or `research`. The reply has `verdict`, `answer`, `sources`, `model`, `search` and `ms`. `GET /health` needs no key.

To replace the key, change it in `.env` and restart. On Azure, keep it in Key Vault or an app setting, never in code.

By default only this computer can connect. With `HOST=0.0.0.0`, HEINJI?! serves the API only, over plain HTTP, so put it behind HTTPS.

## Use it from AI apps (MCP)

HEINJI?! is also an MCP server with two tools: `fact_check` and `research`.

On this computer, which needs no key:

```
claude mcp add --scope user heinji -- C:\path\to\heinji\target\release\heinji.exe mcp
```

Or in an app's MCP settings file:

```json
{"mcpServers": {"heinji": {"command": "C:\\path\\to\\heinji\\target\\release\\heinji.exe", "args": ["mcp"]}}}
```

Over HTTP, use `/mcp` on a running copy, with the header `Authorization: Bearer <HEINJI_API_KEY>`.

## GitHub Actions

Every push to `main` runs the tests, builds a container, checks it, and publishes it to GitHub's container registry as `ghcr.io/<owner>/heinji`. Actions builds the app but doesn't keep it running; a host such as Azure Container Apps does that.

## Hosted copy

The API also runs on Azure App Service's free plan (resource group `heinji`). To update it, download the `heinji-linux` files from the latest Actions run, zip them, and run:

```
az webapp deploy -g heinji -n <app name> --src-path heinji.zip --type zip
```

Its address and key are in `.env` as `HEINJI_AZURE_URL` and `HEINJI_AZURE_KEY`.
