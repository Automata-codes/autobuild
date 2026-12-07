# Autobuild — brand (Automata family)

Product **Autobuild**, repo/folder **autocodes**, maker **Automata**.
The binary is `autobuild`. Clients and engineers should meet one word
everywhere: Autobuild.

## Mark

Original gear-robot, drawn for Autobuild (`assets/logo.svg`, `assets/icon.svg`):
a 10-tooth steel gear in the Automata metal gradient (`#f2f4f7 → #767b85`),
dark face, code-chevrons `</>` as the brow, the family smile, and Automata's
single red antenna light `#c43b3b`. It works at 16 px as a favicon glyph and
as the 1024 px rounded-square icon on `#0c0e10`.

It deliberately does **not** resemble any upstream coding-agent mark: no
upstream logo, shape, colour-pair or letterform trick is reused.

## Palette (source: `branding/tokens.json`, mirrored in `src/theme.rs`)

| Role | Hex | Use |
| --- | --- | --- |
| bg | `#0c0e10` | app background |
| bg-elev / bg-card | `#141619` / `#181b1f` | panels, cards |
| border | `#262a30` | hairlines |
| text / text-dim | `#eceef1` / `#9ba1ab` | primary / secondary |
| accent | `#c9ced6` | steel accent, buttons |
| ok / warn / err | `#46a866` / `#d0a92b` / `#cf4a43` | status only |
| antenna-red | `#c43b3b` | the one warm note — logo dot, alerts |

Steel-gray first, colour only when it means something. That restraint is
what reads "pro" next to louder tools.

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
