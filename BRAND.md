# Autobuild — brand (Automata family)

Product **Autobuild**, repo/folder **autocodes**, maker **Automata**.
The binary is `autobuild`. Clients and engineers should meet one word
everywhere: Autobuild.

## Mark

Gold gear-robot, drawn for Autobuild (`branding/logo.png` at 1024 px,
`branding/icon-64.png`, vector twin `assets/logo.svg`/`assets/icon.svg`):
a 10-tooth amber gear (`#f0a22e`) glowing on deep navy (`#0a0d18`), a silver
robot head with an amber antenna light (`#f7b733`), and a black face screen
carrying the amber terminal prompt `>_` — the product in one glyph. In the
terminal the splash renders this exact asset (`scripts/render_logo.py` →
`src/logo_art.rs`): truecolor half-blocks where supported, braille dots
otherwise, plain wordmark in pipes. It works at 16 px as a favicon glyph and
as the 1024 px rounded-square icon.

It deliberately does **not** resemble any upstream coding-agent mark: no
upstream logo, shape, colour-pair or letterform trick is reused.

## Palette (source: `branding/tokens.json`, mirrored in `src/theme.rs`)

| Role | Hex | Use |
| --- | --- | --- |
| bg | `#0a0d18` | app background (matches the mark's navy) |
| bg-elev / bg-card | `#111524` / `#171c2e` | panels, cards |
| border | `#232a42` | hairlines |
| text / text-dim | `#eceef1` / `#9ba1ab` | primary / secondary |
| accent | `#c9ced6` | silver robot steel, buttons |
| ok / warn / err | `#46a866` / `#d0a92b` / `#cf4a43` | status only |
| gear-amber | `#f0a22e` | the one warm note — gear ring, splash rule |
| antenna-amber | `#f7b733` | antenna light in the mark |

Navy and silver first, amber only when it means something. That restraint
is what reads "pro" next to louder tools.

## Voice

Direct, precise, calm. Not hype ("revolutionary synergy"), not blunt
("just run it"). Do: *"Wrote src/main.rs (approval recorded)."* Don't:
*"Magic! Your code is DONE!!!"*

Rewritten core strings: splash tagline *"A professional coding agent in your
terminal"*, prompt `autobuild ›`, blocked-shell message names the exact env
var to set.

## Name checks — to run before spending money

Marked **to run**, never assumed available: USPTO TM search (classes 9/42),
EUIPO/TMview, WIPO Global Brand, `autobuild` domain/.io/.dev, GitHub org +
handle search, app-store exact-name search. Screening only — a trademark
lawyer clears a name for launch.

## Sweep

`python3 scripts/sweep.py .` fails if upstream names, domains or brand
colours survive anywhere outside `docs/` research notes and the `NOTICE`.
Every line of product code, copy and assets here is original.
