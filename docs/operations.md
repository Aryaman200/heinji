# Setup and operations

[Back to the README](../README.md)

- [Requirements](#requirements)
- [Settings](#settings)
- [How an answer is made](#how-an-answer-is-made)
- [Sources](#sources)
- [Security and privacy](#security-and-privacy)
- [Hosting on Azure](#hosting-on-azure)
- [GitHub Actions](#github-actions)
- [Troubleshooting](#troubleshooting)
- [Development](#development)

## Requirements

- [Rust](https://rustup.rs) 1.88 or later. On Windows, its installer also offers the Visual Studio C++ build tools, which are required.
- A [Gemini API key](https://aistudio.google.com/apikey).
- An internet connection.

## Settings

HEINJI?! reads environment variables first, then `.env`. Restart it after a change. Because environment variables win, a `GEMINI_API_KEY` set in Windows overrides the one in `.env`.

| Setting | Default | Purpose |
|---|---|---|
| `GEMINI_API_KEY` | none | Required. Your Gemini key |
| `GEMINI_MODEL` | `gemini-2.5-flash` | The model to try first |
| `CONTACT` | none | An email or web page that identifies you to the source services. Raises Wikipedia's limit from about 10 to 200 requests a minute |
| `HEINJI_API_KEY` | none | Turns on the [API and HTTP MCP server](integrations.md) |
| `PORT` | `7878` | The port to listen on. `start.bat` always uses 7878 |
| `HOST` | `127.0.0.1` | Leave as is on your own computer. Any other address serves the API only |

`HEINJI_AZURE_URL` and `HEINJI_AZURE_KEY` may also be in `.env`. They are a note of the hosted copy's address and key, and the app ignores them.

## How an answer is made

1. **Google first.** HEINJI?! asks Gemini to answer with Google Search. If the key has no quota for that, it moves on to step 2 and doesn't try Google again for an hour.
2. **Plan.** Gemini chooses what to look up and which services suit the question.
3. **Search.** The services are searched at the same time. Retracted papers, where Europe PMC marks them, and off-topic papers are dropped.
4. **Answer.** Gemini writes an answer from the numbered sources and cites them. In Fact-check mode, a claim the sources don't address must be marked Unproven.

If Google doesn't offer the first model to your key, HEINJI?! switches to `gemini-3.5-flash-lite`. If Gemini is overloaded it retries twice, and if a reply stops partway it asks once more.

## Sources

| Service | Used for | Notes |
|---|---|---|
| [Wikipedia](https://www.wikipedia.org) | General knowledge | English edition |
| [Europe PMC](https://europepmc.org) | Medical and life science papers | Reviews come first, preprints are labelled |
| [DOAJ](https://doaj.org) | Papers in any subject | Open access journals vetted by DOAJ |
| [ERIC](https://eric.ed.gov) | Education research | Peer-reviewed only |
| [MedlinePlus](https://medlineplus.gov) | Health topics | US National Library of Medicine |
| [World Bank](https://data.worldbank.org) | Country statistics | Latest six values of a series |

For papers, HEINJI?! reads the abstract, not the full text. For Wikipedia, it reads the opening and the paragraphs that best match the question.

## Security and privacy

- **Your Gemini key** stays on the server and is sent only to Google.
- **Your questions** go to Google. Search terms, and sometimes the full claim, go to the source services.
- **Chats** are stored in your browser, not on the server.
- **The chat page** has no login, so only the computer running it can open it. With `HOST` set to another address, the page is turned off and `HEINJI_API_KEY` must be at least 32 characters.
- **`.env`** holds your keys and is excluded from Git. Never commit or share it.

## Hosting on Azure

The hosted copy runs on Azure App Service's free Linux plan, in the resource group `heinji`. It serves the API and MCP only. The free plan allows 60 minutes of processor time a day and sleeps when idle.

Replace `<app>` below with the app's name, which is the first part of `HEINJI_AZURE_URL`.

**Update it.** Pushing to GitHub doesn't update Azure. After the Actions run passes:

```powershell
gh run download -n heinji-linux -D heinji-linux
```
```powershell
Compress-Archive heinji-linux\* heinji.zip -Force
```
```powershell
az webapp deploy -g heinji -n <app> --src-path heinji.zip --type zip
```

**Replace its key.** The app restarts by itself. Update your callers and `.env` too.

```powershell
az webapp config appsettings set -g heinji -n <app> --settings HEINJI_API_KEY=<new key> -o none
```

**See its logs.**

```powershell
az webapp log tail -g heinji -n <app>
```

**Remove it.** This permanently deletes everything in the group.

```powershell
az group delete -n heinji
```

**Set up a new one.** Create a Linux web app and use these settings, then deploy as above:

- App settings: `GEMINI_API_KEY`, `HEINJI_API_KEY`, `PORT=8080`, `WEBSITES_PORT=8080` and `SCM_DO_BUILD_DURING_DEPLOYMENT=false`. `CONTACT` is optional.
- Startup command: `sh /home/site/wwwroot/run.sh`
- HTTPS only: on

To host it elsewhere, use the container described below. It listens on port 8080 and needs the two keys. Put it behind HTTPS.

## GitHub Actions

Every push to `main` runs [`build.yml`](../.github/workflows/build.yml), which:

1. runs the tests
2. builds a container and checks that it starts, asks for a key and doesn't serve the chat page
3. saves the Linux files as `heinji-linux` for 7 days
4. publishes the container to GitHub's registry as `ghcr.io/<owner>/heinji`

## Troubleshooting

| Problem | What to do |
|---|---|
| "No Gemini API key found" | Add `GEMINI_API_KEY` to `.env` and restart |
| "Gemini rejected the API key" | Check the key. A Windows environment variable overrides `.env` |
| "Your Gemini quota is used up for now" | Wait a minute, or check your limits in Google AI Studio |
| "Gemini is overloaded right now" | Click **Try again** after a moment |
| "The sources are limiting requests" | Wait a minute. Set `CONTACT` to raise Wikipedia's limit |
| "Port 7878 is unavailable" | Another program is using it. Close it, or set `PORT` and run `cargo run --release` |
| The build says "Access is denied" | HEINJI?! is still running. Close it, and any AI app using its MCP server, then build again |
| The hosted copy is slow to reply | It was asleep. The next request will be faster |

## Development

```powershell
cargo test
```
```powershell
cargo run --release
```

The page is built into the program, so rebuild and restart after changing anything in `ui`.

| Path | Contents |
|---|---|
| `src/main.rs` | Settings, routes and the local-only check |
| `src/gemini.rs` | Calls to Gemini, prompts, streaming and citations |
| `src/library.rs` | Searches of the source services |
| `src/api.rs` | `POST /v1/ask` and key checking |
| `src/mcp.rs` | The MCP server |
| `ui/` | The page, fonts and licences |
| `deploy/run.sh` | Startup script for Azure |
