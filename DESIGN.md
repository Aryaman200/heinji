# Design

HEINJI?! borrows from Indian truck-tail sign painting: flat enamel panels and brushed lettering with a block shade. The layout and controls stay those of a familiar chat app.

## Principles
- Evidence leads. Each source has a colour and a number, shared by its citation, its card and the sentences it supports.
- Colour is never the only signal: sources have numbers, verdicts have words and icons.
- Painted lettering is for the name, the greeting and verdict reactions only. Everything else is set in Anek.
- The Hindi reaction always sits next to the plain English verdict.

## Colour (tokens in `ui/style.css`)
| Role | Light | Dark |
|---|---|---|
| Ground / sheet | `#e6f1ee` / `#ffffff` | `#0a1d20` / `#122c30` |
| Shell (sidebar) | `#0b4b50` | `#06282c` |
| Ink / soft | `#0f2a2e` / `#46636a` | `#e4f2ef` / `#9dbbb9` |
| Action | marigold `#ffc21a` | same |
| Verdict boards | leaf `#0d6237`, marigold, vermilion `#ad2318`, slate `#35505a` | same |

## Type
- Shrikhand: painted lettering, 3 to 4rem.
- Anek Latin and Devanagari: all other text. Reading size 1.125rem at 1.6.

## Icons
Phosphor, bold weight, inlined as a sprite in `ui/index.html`. The eyes are custom: logo, greeting, and the sign that a search is running.

## Motion
150 to 400ms, ease-out, and only to show a change. Two larger moments: the verdict brushes on, and the message box glides from the greeting into the chat. All motion stops with reduced motion on.
