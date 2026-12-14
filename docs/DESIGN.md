# Raze design

## Intent

An uninstaller is a tool you hand the power to delete things. The interface should feel like a
precise instrument: calm, dense, and honest about what is going to happen. Nothing decorative
competes with the information that decides whether a deletion is safe.

## Principles

1. **One signal colour, reserved for destruction.** Red appears only on buttons and badges that
   remove something. If red is on screen, something can be deleted from there.
2. **Show the why.** Every leftover carries a confidence and the reasons behind it.
3. **Nothing hidden behind motion.** Motion only marks a state change (a switch flipping, a spinner
   while work runs). Reduced-motion settings are respected.
4. **Native first.** Segoe UI Variable and Cascadia Mono ship with Windows 11; there are no web
   fonts, so the app is fully offline and looks at home on the platform.
5. **Keyboard complete.** Every action is reachable without a mouse (see README).

## Tokens

Defined in `apps/raze-ui/src/styles.css`; light and dark follow the system.

| Token | Light | Dark | Use |
|---|---|---|---|
| `--bg` | `#f5f5f3` | `#101012` | Window background: warm paper / near-black |
| `--surface` | `#ffffff` | `#17171a` | Cards, detail panel, sheets |
| `--text` | `#16161a` | `#ececef` | Ink; also the primary button and high-confidence meters |
| `--muted` | `#64646c` | `#a1a1a9` | Secondary text |
| `--signal` | `#d93a3f` | `#f0575c` | Destructive actions only |
| `--ok` | `#1d7f4f` | `#46c487` | Completed, reclaimed |

Type: 13 px base for dense tables, 20 px display headings, tabular numerals for every number.
Radii: 6 px for controls, 10 px for panels, 12 px for sheets.

## Mark

`assets/brand/logo.svg`: a solid block cut on the diagonal, with the severed half pushed
away in signal red. That is the product in one picture: the app on one side, what Raze takes away
on the other. It holds at 16 px because it is two triangles. All raster sizes in
`apps/raze-ui/src-tauri/icons/` are generated from that one SVG (`npx tauri icon`).

`mark.svg` is the single-colour version (uses `currentColor`), and `wordmark.svg` is the
horizontal lockup.
