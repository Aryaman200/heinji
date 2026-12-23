# API and MCP

[Back to the README](../README.md)

Use the [API](#api) from your own code. Use [MCP](#mcp) to give AI apps such as Claude the ability to fact-check and research.

## Addresses and keys

| Copy | Address | Key |
|---|---|---|
| On your computer | `http://localhost:7878` | `HEINJI_API_KEY` in `.env` |
| Hosted | `HEINJI_AZURE_URL` in `.env` | `HEINJI_AZURE_KEY` in `.env` |

The two keys are different. If `HEINJI_API_KEY` isn't set, make one up of at least 32 random characters, add it to `.env` and restart.

Anyone with a key can use up your Gemini quota. Keep keys out of code, Git, web pages and mobile apps. On a server, store them as secrets.

## API

### Ask a question

`POST /v1/ask`

Send the key as `Authorization: Bearer <key>` or `x-api-key: <key>`.

| Field | Required | Value |
|---|---|---|
| `question` | Yes | The claim or question, 1 to 8000 characters |
| `mode` | No | `check` (default) or `research` |

Each request stands alone, so include any context the question needs. Replies usually take 5 to 15 seconds. Allow 120 seconds before giving up.

**PowerShell**

```powershell
$key = "<key>"
Invoke-RestMethod -Method Post -Uri "http://localhost:7878/v1/ask" `
  -Headers @{ Authorization = "Bearer $key" } -ContentType "application/json" `
  -Body '{"question": "Lightning never strikes the same place twice."}'
```

**curl** (macOS, Linux or Git Bash)

```bash
curl http://localhost:7878/v1/ask \
  -H "Authorization: Bearer $HEINJI_KEY" \
  -H "Content-Type: application/json" \
  -d '{"question": "Lightning never strikes the same place twice."}'
```

**Python**

```python
import os, requests

reply = requests.post(
    "http://localhost:7878/v1/ask",
    headers={"Authorization": f"Bearer {os.environ['HEINJI_KEY']}"},
    json={"question": "Does homework improve school results?", "mode": "research"},
    timeout=130,
)
reply.raise_for_status()
print(reply.json()["answer"])
```

### Reply

```json
{
  "verdict": "False",
  "answer": "The idea that lightning never strikes the same place twice is a common myth, and lightning frequently strikes the same place more than once [3]. …",
  "sources": [
    {
      "number": 3,
      "title": "Lightning",
      "url": "https://en.wikipedia.org/wiki/Lightning",
      "site": "Wikipedia",
      "type": "encyclopedia",
      "note": ""
    }
  ],
  "model": "gemini-3.5-flash-lite",
  "search": "Wikipedia",
  "ms": 7536
}
```

| Field | Meaning |
|---|---|
| `verdict` | `True`, `Mostly true`, `Mixed`, `Mostly false`, `False` or `Unproven`. `null` for research, or if there was no claim to check |
| `answer` | Markdown, with citations like `[3]` |
| `sources` | The cited sources only. `number` matches the citation, so numbers can have gaps. An empty list means nothing was cited |
| `sources[].type` | `encyclopedia`, `journal`, `preprint`, `health`, `education` or `statistics`. `null` for Google Search results |
| `sources[].note` | A label such as "Systematic review", or empty |
| `model`, `search`, `ms` | The model, the services used and the time taken in milliseconds |

### Errors

Errors are JSON with one field, `error`, that says what went wrong.

| Status | Meaning | What to do |
|---|---|---|
| 400 | The JSON or question isn't valid | Fix the request |
| 401 | Missing or wrong key | Check the key and which copy you're calling |
| 429 | Four questions are already running | Wait a few seconds and retry |
| 502 | Gemini or the sources failed | Read `error`, then retry later |
| 503 | No key is set on the server | Set `HEINJI_API_KEY` and restart |
| 504 | It took longer than 120 seconds | Retry |

### Check that it's running

`GET /health` replies `ok` and needs no key.

## MCP

The MCP server has two tools:

| Tool | Input | Result |
|---|---|---|
| `fact_check` | `claim` | A verdict, an explanation and sources |
| `research` | `question` | An answer and sources |

Use the local or the hosted option, not both, because they share a name.

### Local, on this computer

The AI app starts HEINJI?! itself, so you don't need `start.bat` or a key for it. Run `start.bat` once beforehand so the program is built, and change the path below to where your copy is.

**Claude Code**

```powershell
claude mcp add --scope user heinji -- C:\path\to\heinji\target\release\heinji.exe mcp
```

**Claude Desktop, Cursor and others:** add this to the app's MCP settings file, then restart the app.

```json
{
  "mcpServers": {
    "heinji": {
      "command": "C:\\path\\to\\heinji\\target\\release\\heinji.exe",
      "args": ["mcp"]
    }
  }
}
```

### Hosted, from any device

Connect to `<HEINJI_AZURE_URL>/mcp` over HTTP and send the key in a header. In Claude Code:

```powershell
claude mcp add --scope user --transport http heinji <HEINJI_AZURE_URL>/mcp --header "Authorization: Bearer <HEINJI_AZURE_KEY>"
```

Apps that can only connect by signing in on a login page aren't supported.

### Try it

Ask your AI app: "Use heinji to fact-check this: humans only use 10% of their brains."

If the tools don't appear, restart the app and check the path or key. While an AI app is using the local option, Windows locks `heinji.exe`, so close the app before rebuilding.
