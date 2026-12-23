# HEINJI?!

HEINJI?! checks claims and answers research questions, and shows which source supports each sentence. The name is the surprised Hindi "hain ji?!" ("wait, what?!").

![A fact-check of "Lightning never strikes the same place twice", with the verdict False and its source](docs/images/fact-check.png)

- **Fact-check** a claim and get a verdict from False to True, or Unproven.
- **Research** a question and get a short answer with numbered sources.
- **Trace the evidence.** Every source has a colour and number, and quotes its closest matching passage.
- **Use it anywhere:** in your browser, through an HTTP API, or from AI apps through MCP.

The server is written in Rust. The page is plain HTML, CSS and JavaScript with no frontend dependencies.

## Quick start (Windows)

You need [Rust](https://rustup.rs) and a [Gemini API key](https://aistudio.google.com/apikey).

1. Copy `.env.example` to `.env`, open it, and put your key after `GEMINI_API_KEY=`.
2. Double-click `start.bat`. The first run takes a minute or so to build.
3. Your browser opens http://localhost:7878. Pick **Fact-check** or **Research** and type.

On Linux or macOS, use `cargo run --release` for step 2 and open the page yourself.

## Documentation

| Guide | What it covers |
|---|---|
| [User guide](docs/user-guide.md) | Checking claims, research, reading the evidence, managing chats |
| [API and MCP](docs/integrations.md) | Calling HEINJI?! from your own code or from AI apps |
| [Setup and operations](docs/operations.md) | Settings, sources, hosting, security, troubleshooting, development |
| [Design notes](DESIGN.md) | Colours, type, icons and motion |

## Limits

HEINJI?! is an aid, not an authority. An AI writes the answers and can misread a source, so open the sources for anything important. Unless your Gemini key has Google Search quota, it is weak on breaking news.

## Credits

Fonts: Shrikhand and Anek, under the SIL Open Font License. Icons: Phosphor, under the MIT License. The licence files are in [`ui`](ui).
