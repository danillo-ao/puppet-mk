# Design: Anodised Hi-Fi

Puppet MK looks like 1960s–80s German audio equipment in black anodised aluminium: quiet
charcoal surfaces, engraved-style labels, and colour that only ever means a signal.
Chosen in the impeccable direction round (safer register, dark-first, seed:8e15f0e290101078).
Reference sketch: `.impeccable/mocks/decision/grounded-braun.html`.

Mode: **Operate**. The world lends type, palette, density and one signature move; layout,
navigation and controls stay standard (shadcn/ui + Base UI).

## Signals (the signature move)

Colour is reserved for state. Never use these for decoration.

| Token | Dark | Light | Means |
|---|---|---|---|
| `--signal` | `#ff7a1a` | `#c2530a` | In control: the master's lamp, the client that has the cursor |
| `--ok` | `#5fcf80` | `#1f8a4c` | Connected / healthy |
| `--warn` | `#f0b35a` | `#9a6200` | Needs attention (missing permission, degraded) |
| `--destructive` | `#ff7b6e` | `#b8322a` | Error, destructive action |
| `--puppet` | `#6fa8ff` | `#2c62c9` | This machine is a puppet |

The **role lamp** (sidebar, top-left) is a solid dot in `--role`: `--signal` on a master,
`--puppet` on a puppet (`[data-mode]` on `<html>`). The focus ring and text selection use
`--role` too, so the role is legible everywhere. Lamps are flat dots, no glow.

## Surfaces

| Token | Dark | Light |
|---|---|---|
| `--background` | `#141517` | `#f3f4f5` |
| `--sidebar` | `#1f2124` | `#e6e8eb` |
| `--card` | `#1a1c1f` | `#ffffff` |
| `--border` (hairline seams) | `#2c2f33` | `#d5d8dc` |
| `--foreground` | `#eceef1` | `#17181a` |
| `--muted-foreground` | `#a7abb2` | `#55595f` |

Theme follows the OS (`prefers-color-scheme`). Panels are separated by 1px seams, not shadows.
The only shadow is a 1px offset under a selected segment.

## Type

- **Manrope Variable**: all UI text. Page title 26px/700, body 14–15px, labels 600.
- **JetBrains Mono Variable**: data only (IP addresses, latency, versions) and the 11px
  uppercase tracked "engraved" labels (`tracking-[0.14em]`). Not for decoration.
- Tabular numerals everywhere. Body measure ≤ 68ch.
- Both fonts are self-hosted via `@fontsource-variable`; the app must work offline.

## Layout

- Shell: 236px sidebar (role lamp, machine name, role; then nav) + scrolling content.
- Pages use `Page` (`src/components/layout/PageHeader.tsx`): title, lead, content capped at 980px.
- Settings are rows separated by top seams: label + hint left, control right.
- Lists of clients are tables (name, system, address, latency, state), not cards.
- Destructive actions (remove client, restart service) sit apart from other actions, outline
  until focused.

## Motion

Following Emil Kowalski's rules: no animation on keyboard-driven or high-frequency actions.
Press feedback `scale(0.97)` at 150ms with `--ease-out: cubic-bezier(0.23, 1, 0.32, 1)`.
Transition specific properties, never `all`. Hover colour changes 150ms. Respect
`prefers-reduced-motion`.

## States

Every view has: empty (dashed seam box with a next step), loading, error (toast via Sonner,
names the problem), disabled (50% opacity). Offline clients stay listed and dimmed, never
removed silently.

## Language

English and pt-BR (`src/i18n/locales`). Use the CLAUDE.md terms: client, master, puppet
(pt-BR: cliente, mestre, fantoche).
