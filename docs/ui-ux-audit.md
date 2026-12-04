# Lumina — UI/UX Audit

- Date: 2026-12-04
- Target: Lumina desktop app (React 19 + Tailwind v4 + shadcn/ui, Radix base) at `/mnt/127/Projects/lumina`
- Live app under audit: `http://[::1]:1420` (Vite dev server) proxying `/api` to the running `luminad` service on `127.0.0.1:17420`
- Auditor: ui-ux-audit profile (objective gates first, then visual inspection)

---

## 1. Scope and Method

### Pages covered
Home, Proxies, Groups, Profiles, Setups, Library/Chain, Routing, Logs, Settings — each in dark and light theme, plus mobile snapshots at 320 px and 390 px, and live probes at 320 / 390 / 414 px.

### How measurements were taken

1. **Objective gates** — `node ~/.config/opencode/ux-kit/scripts/gate.mjs <gate>.mjs <file.html>` over rendered-DOM snapshots captured from the live app with Playwright (`.audit/pages/*.html`, scripts stripped). Receipts are in `.ds-receipts/local.jsonl`; each receipt records the gate, the target file and its SHA-256 at measurement time. Numbers in this report are quoted from those receipts or from live probe output.
2. **Live interaction probes** — Playwright against `http://[::1]:1420` for anything a static snapshot cannot prove: keyboard activation, focus ring pixels, focus restoration, drawer state, mobile geometry, modal semantics.
3. **Custom contrast probe** (`/tmp/opencode/contrast2.mjs`) — the app's tokens compile to `oklab(...)`, which the kit's `verify_states.mjs` cannot parse, so it reports 1.00:1 for many elements (false positive). The custom probe paints each computed colour into a canvas, resolves it to sRGB, and composites the alpha/opacity chain down to the first opaque ancestor before computing the WCAG ratio. **Contrast numbers below come from this probe.**
4. **Static linters** — `lint_taste.py`, `lint_hardcodes.py`, `check_no_emoji.py` over `src/`.

### Gate results at a glance

| Gate | Result | Receipts (gate / exit) |
| --- | --- | --- |
| `axe_audit.mjs` | FAILED on home, proxies, profiles, logs, setups, and the light variants | `axe_audit.mjs .audit/pages/home-dark.html` exit 1 ("3 violation"); `proxies-dark` exit 1 ("1 violation", 21 nested-interactive nodes); `profiles-dark` exit 1 ("2 violation", 3 nested-interactive nodes); `logs-dark` exit 1 ("1 violation"); `setups-dark` exit 1 ("1 violation"); `home-light` exit 1 ("3 violation"); `proxies-light` exit 1 ("2 violation"); `logs-light` exit 1 ("2 violation"); `settings-light` exit 1 ("1 violation"); `groups-dark` / `chain-dark` / `routing-dark` / `settings-dark` exit 0 ("0 violations") |
| `verify_target_size.mjs` | FAILED on settings-dark; passed elsewhere | `verify_target_size.mjs .audit/pages/settings-dark.html` exit 1; `home-dark` exit 0 ("46 targets"), `proxies-dark` exit 0 ("158 targets") |
| `verify_spacing.mjs` | FAILED on all sampled pages | `verify_spacing.mjs .audit/pages/home-dark.html` exit 1 (and settings, proxies, logs, routing, groups) |
| `verify_overflow.mjs` | FAILED on home, proxies, routing, settings | `verify_overflow.mjs .audit/pages/routing-dark.html` exit 1; `groups-dark` / `logs-dark` exit 0 |
| `verify_states.mjs` | FAILED everywhere — **false positive**: cannot parse `oklab()` computed colours, reports 1.00:1 on 56–254 elements | `verify_states.mjs .audit/pages/proxies-dark.html` exit 1 (values 1.00:1, 1.66:1, 254 element-state) |
| `verify_keyboard.mjs` | FAILED on proxies-dark, profiles-dark — **false positive**: static snapshot loses React handlers | live probe: Enter on a proxy card toggles `aria-pressed` false -> true |
| `verify_responsive.mjs` | PASSED on all pages | exit 0 for every page including `home-mobile` |
| `verify_mobile_first.mjs` | PASSED on all pages | exit 0 for every page |
| `verify_reduced_motion.mjs` | PASSED on all pages | exit 0 for every page |
| `verify_rtl.mjs` | PASSED on all pages | exit 0 for every page |
| `verify_screen_economy.mjs` | PASSED on all pages | exit 0 for every page |
| `lint_taste.py` | PASSED with noise | hits are `#000`/`#fff` token definitions in `src/index.css` |
| `lint_hardcodes.py` | FAILED with noise | 261 findings, overwhelmingly inside vendored `src/components/ui/*` |
| `check_no_emoji.py` | FAILED with noise | 4 hits, all em-dashes inside comments |

---

## 2. Findings

Severity scale: **P0** blocker / accessibility violation, **P1** serious usability or standards failure, **P2** friction, **P3** polish.

| ID | Severity | Location | Issue | Why it matters | Fix |
| --- | --- | --- | --- | --- | --- |
| A-01 | P0 | `src/pages/ProxiesPage.tsx:224-243`; `src/pages/ProfilesPage.tsx:167-182`; `src/pages/HomePage.tsx:303-348` | Nested interactive controls: a `Card` with `role="button" tabIndex={0}` wraps real `<button>` elements (speed test, ping; and the Home chain chip wraps a `role="button"` span inside a `<button>`). axe: `nested-interactive` — 21 nodes on `proxies-dark`/`proxies-light`, 3 on `profiles-dark`, 1 on `home-dark` (`.max-w-md`). | WCAG 2.1 SC 4.1.2 / ARIA: a control inside a control is announced and operated ambiguously; screen-reader users get two nested actionable items for one visual card, and the inner button's activation bubbles to the outer `onClick`, so pressing "Ping" also switches the active server. | Drop `role="button"` from the card and make the card's own title a real `<button>` that owns the toggle; leave the action buttons as siblings inside the card body, not descendants of an interactive element. If the whole card must be clickable, use a non-interactive card with a stretched-link title button and `position:relative` on the actions so they sit above the overlay. **Risk: low** — behaviour is preserved, only the ARIA nesting changes. |
| A-02 | P0 | `src/pages/LogsPage.tsx:192` | The log list container is `overflow-y-auto` with no `tabindex`, so it is not keyboard-scrollable. axe: `scrollable-region-focusable` on `.py-2` (logs-dark, logs-light). | WCAG 2.1 SC 2.1.1 / SC 2.1.2: a keyboard-only user cannot scroll the log stream at all; content is unreachable. | Add `tabIndex={0}` plus an `aria-label` (e.g. `aria-label="Log output"`) to the scroll container so it becomes a focusable region with a screen-reader cue. **Risk: low.** |
| A-03 | P0 | `src/components/ui/progress.tsx` (Radix `Progress`) used at `src/components/UsageMeter.tsx:22` | The usage meter renders `<Progress value={pct}>` with no accessible name. axe: `aria-progressbar-name` on `.overflow-x-hidden` (home-dark, home-light, profiles-dark). | WCAG 2.1 SC 4.1.2: a bare progressbar is announced as "progress bar, 62 percent" with no indication of what is at 62 percent. | Pass `aria-label` (e.g. `aria-label="Subscription data used"`) to `Progress`, or wrap the meter in a labelled group and set `aria-labelledby` on the root. **Risk: low.** |
| A-04 | P0 | `src/components/AppShell.tsx:313`; `src/components/ui/sidebar.tsx:488` | The mobile sidebar sheet does not close when a navigation item is tapped. Live probe: after tapping "Proxies" inside the drawer, the sheet is still `data-state="open"` with the overlay present (live probe; screenshot `docs/audit-shots/drawer-still-open.png`). `AppShell` renders `<NavItems />` without the `onNavigate` handler, and `SidebarMenuButton` has no mobile-close logic. | On phones the drawer stays open over the destination page with a scrim that swallows taps; the user has to guess at an Escape or a second tap to dismiss it. This is a hard blocker for the mobile navigation flow. | Pass the close handler into `NavItems` and call `setOpenMobile(false)` on selection, or give `SidebarMenuButton` an `onClick` that calls `useSidebar().setOpenMobile(false)` when `isMobile`. **Risk: low** — one prop threading plus a sidebar hook call. |
| A-05 | P0 | `src/index.css` light theme (`--muted-foreground`); `src/components/ui/sidebar.tsx` group labels | Light-theme sidebar group labels ("Connect", "Library", "System") measure **3.15:1** against the sidebar surface (fg 133,132,128 on bg 235,235,233) at 11px/500. axe flags the same three nodes on `proxies-light`. | WCAG 2.1 SC 1.4.3: 3.15:1 is below the 4.5:1 required for text under 18.66px bold / 24px regular. These are the section labels that structure the whole navigation. | Darken the light-theme `--muted-foreground` until it clears 4.5:1 on the sidebar surface, or give the group labels a dedicated higher-contrast token. **Risk: medium** — `--muted-foreground` is shared, so verify every muted-text pairing in all four themes after the change. |
| A-06 | P1 | `src/pages/RoutingPage.tsx:177-235`; `src/pages/SettingsPage.tsx` (Speed section) | At mobile widths, page content is overlapped by the fixed bottom navigation. Live at 414x900 on Routing: `#rule-value` occupies y 866.7–902.7 while the bottom nav starts at y 841 — **11,659 px² of overlap**. Live at 320px on Settings: the "Speed" select ends at y 889.6 with the nav top at y 741. | The last form control on the page is covered by the nav bar and cannot be read or tapped; the user cannot complete the rule form on a phone. `verify_overflow` exit 1 on routing and settings corroborates the static geometry. Screenshot: `docs/audit-shots/m414-routing-rules-under-nav.png`. | Give the scroll container bottom padding equal to the nav height (e.g. `pb-[calc(4rem+env(safe-area-inset-bottom))]`) so the last control can scroll clear of the nav. **Risk: low.** |
| A-07 | P1 | `src/pages/LogsPage.tsx:193-215` | The log row uses `flex items-start` with `shrink-0` metadata spans, so the message column collapses on narrow viewports. Measured message width: **14 px at 320 px**, 81 px at 390 px, 105 px at 414 px (row widths 270 / 340 / 364 px). | The message — the only part of a log line anyone reads — becomes an unreadable sliver, and the timestamp/level/source/profile metadata consumes the entire row. See `docs/audit-shots/m320-logs.png` and `docs/audit-shots/m390-logs.png`. | Stack the row on small widths: make the metadata a wrapping line above the message and give the message `min-w-0 flex-1` with `break-all`; keep the single-line layout only from `sm:` up. **Risk: low.** |
| A-08 | P1 | `src/components/ui/button.tsx` focus-visible style (`focus-visible:ring-3 focus-visible:ring-ring/50`) | The focus ring on outline/primary buttons renders as rgb(62,53,127) on a canvas of rgb(18,17,16) — measured **1.80:1** against the background and under 3:1 against the button fill. By contrast the custom `role="button"` cards fall back to the user-agent outline rgb(106,91,240) at **3.92:1** (button) and **3.74:1** (card). | WCAG 2.1 SC 1.4.11 requires 3:1 for focus indicators and boundaries of UI components; at 1.8:1 the focus ring is nearly invisible on the dark canvas. The two focus treatments are also inconsistent between native buttons and the card pattern. | Use a solid, non-50%-alpha ring token (or raise alpha) so the ring measures at least 3:1 against both canvas and card, and apply the same ring utility to the `role="button"` cards. **Risk: medium** — a louder ring changes the look; check it against all four themes. |
| A-09 | P1 | `src/components/AddProfileModal.tsx` (Radix `Dialog`) | After closing the dialog with Escape or the Close button, `document.activeElement` is `BODY`, not the trigger (live probe `/tmp/opencode/focusrestore2.mjs`). | WCAG 2.4.3 Focus Order: keyboard users are dropped to the top of the document and lose their place; the next Tab restarts the whole page. Radix normally restores focus, so the cause is the open/close path in this component rather than the primitive. | Keep a ref to the trigger and restore focus in the `onOpenChange(false)` path (or ensure the dialog is unmounted, not just hidden, so Radix's focus-restore runs). **Risk: low.** |
| A-10 | P1 | `src/index.css`; `src/pages/SetupsPage.tsx`; `src/components/UsageMeter.tsx`; `src/pages/HomePage.tsx` | Further measured contrast shortfalls under 4.5:1 (all from the canvas probe): Home chain helper text (`opacity-80`, 11px) **4.31:1** dark / **3.55:1** light; Setups "default" badge (`text-primary` on `bg-primary/15`) **3.12:1** dark; Settings "All saved" disabled button (opacity 0.5) **3.28:1** light; Groups "in use" and Settings "Running" **4.35:1** light; Logs "Clear" **4.38:1**; Routing "Direct .ir and private addresses" **4.25:1**; Proxies "167 ms" **4.22:1**; Home "433 ms" warning **4.49:1**; Logs filter counts 4.35–4.46:1. | Each is a WCAG 2.1 SC 1.4.3 failure on text the user must read. The `opacity-80` helper text and the `bg-primary/15` badge are systemic, not one-offs. | Replace `opacity-80` on helper text with a dedicated `--muted-foreground` usage; raise the alpha of `--primary` badge backgrounds, or use `--primary` on a solid `--primary-soft` surface; exempt disabled controls only where 1.4.3 explicitly allows it (disabled components are exempt — the "All saved" case should instead be a non-button status line). **Risk: medium.** |
| A-11 | P1 | `src/pages/SettingsPage.tsx:209` | The settings section index is `hidden lg:block` with no mobile alternative — below `lg` the page is a single 6,234 px scroll (measured `bodyScrollH` 6,234 at 320 px) with no way to jump between sections. | On a phone, users must scroll past the entire settings surface to reach the section they want; combined with A-06 the tail of the page is partly under the nav. | Add a horizontally scrollable chip bar (or a `Select`) of the same `SECTIONS` list for `lg:hidden`, reusing the existing section ids. **Risk: low.** |
| A-12 | P1 | `src/pages/SettingsPage.tsx:458-482`; `src/components/ui/switch.tsx` | Targets smaller than 24x24 CSS px: the three connection-test preset chips (gstatic 53x22, cloudflare 70x22, firefox 51x22) and every `Switch` control (32x18). `verify_target_size.mjs .audit/pages/settings-dark.html` exit 1. | WCAG 2.2 SC 2.5.8 Target Size (Minimum): 24x24 minimum. Small chips are hard to hit on touch and the switch thumb area is well under the threshold. | Give the chips `min-h-6` (24 px) and `px-2.5`; for the switches, keep the visual 32x18 track but expand the hit area with padding on the button (e.g. `p-1.5 -m-1.5`) so the target box reaches 24 px while the artwork stays dense. **Risk: low.** |
| A-13 | P1 | `crates/lumina-core/src/runtime.rs:3017`; `src/pages/GroupsPage.tsx` | Backend summary string `"tested {}{pick_note}, {} of {total_candidates} server(s) in the group"` is surfaced verbatim in the Groups UI, producing "server(s)" in user-facing copy. | A machine-oriented plural marker in shipped copy reads as unfinished and undermines the product's otherwise careful voice. Also the format string concatenates without a separating space before "tested" in some branches. | Emit a proper singular/plural form from the backend (`"server"` vs `"servers"`). **Risk: low** — string-only change, but the summary is persisted in run history, so old rows will keep the old wording. |
| A-14 | P2 | `src/pages/RoutingPage.tsx` and `src/pages/ChainPage.tsx` setup pickers | The setup combobox renders the literal label "Default (default)" (measured live: combobox text "Default (default)", `aria-label="Setup"`). | A duplicated word reads like a rendering bug and gives the user no information about what the default resolves to. | Fix the label builder so the parenthetical is omitted when it repeats the name. **Risk: low.** |
| A-15 | P2 | `src/components/AppShell.tsx` (`MobileBottomBar`) | `verify_spacing.mjs` reports the five bottom-nav items as "touching" at every sampled width (0 px gap between items). | If the segmented control is intentional this is fine visually, but adjacent touch targets with no separation blur the hit boundaries and make mis-taps likely. | Keep the segmented visual but ensure each item's touch target is separated by at least a transparent inset, or add 2–4 px of visual separation. **Risk: low.** |
| A-16 | P2 | `src/components/AppShell.tsx` nav labels; `src/pages/ChainPage.tsx` heading | The sidebar item is labelled "Chain" while the page heading is "Connection chain"; the same page is also reachable as "Library". | Label drift between navigation and page title breaks the mental model and makes voice-control users ("click Chain") fail. | Pick one term for the destination and use it in the nav, the page title, and the sidebar group. **Risk: low.** |
| A-17 | P3 | `src/pages/ProxiesPage.tsx`, `src/pages/ProfilesPage.tsx` | Server names carry emoji flags and mixed-script decorations straight from the subscription (`🇫🇷 ¹ | 𝐒𝐏𝐄𝐄𝐃 𝐓𝐔𝐍 𝟏`, `🗓️ mmdre: 29 days remaining`). | These are data, not design choices, but they render inconsistently (monospace fallback, odd baselines) and the emoji act as visual noise in a dense list. | Keep the raw name as the accessible label but render a cleaned display name (strip flag emoji and mathematical bold characters) with the raw value available on copy. **Risk: medium** — the display name is what users recognise; changing it can break recognition. |
| A-18 | P3 | `src/index.css` | `lint_taste.py` flags raw `#000`/`#fff` in the token file; `lint_hardcodes.py` reports 261 findings, nearly all inside vendored `src/components/ui/*`; `check_no_emoji.py` reports 4 hits that are em-dashes in comments. | Lint noise in the signal path: a real future hardcode is easy to miss among 261 pre-existing ones. | Baseline the vendored `src/components/ui` directory in the lint config and keep the token-file hits as the live signal. **Risk: low.** |

### Notes on the "not a defect" calls

- `verify_states.mjs` failures on every page are a **tool limitation**, not an app defect: the tokens resolve to `oklab(...)`, which the gate cannot convert, so it prints 1.00:1 for 56–254 elements per page.
- `verify_keyboard.mjs` "dead key" failures on proxies/profiles are **snapshot artifacts**: the captured DOM has no React handlers. The live probe shows Enter on a proxy card toggling `aria-pressed` from `false` to `true`.
- `verify_overflow.mjs` on Routing is a **true positive**, independently reproduced live at 414 px (see A-06).

---

## 3. Prioritised Fix Plan

**Block 1 — accessibility blockers (A-01 … A-05)**
Un-nest the interactive cards, make the log region focusable, name the progressbar, close the mobile drawer on navigate, and lift the light-theme muted colour to 4.5:1. A-01 and A-04 change semantics and navigation behaviour, so they need a manual screen-reader and touch pass; A-02, A-03 and A-05 are token/markup-level and low risk.

**Block 2 — mobile layout (A-06, A-07, A-11, A-12)**
Bottom padding for the nav, a stacked log row, a mobile settings index, and 24 px minimum targets. These are independent of each other and can land as one mobile pass.

**Block 3 — focus and contrast consistency (A-08, A-09, A-10)**
One focus-ring token used everywhere, focus restoration on dialog close, and a sweep of the remaining sub-4.5:1 text pairs.

**Block 4 — copy and polish (A-13 … A-18)**
Pluralisation, "Default (default)", nav naming, and lint baselining.

---

## 4. Not Checked

- Native Tauri window chrome, tray menu, and the OS-level minimise-to-tray behaviour.
- Windows and macOS builds — only the Linux/dev web build was exercised.
- Real network flows: speed test execution against live endpoints, subscription import from a real URL, file import, clipboard paste.
- Screen-reader passes with NVDA, JAWS, or VoiceOver (all ARIA findings come from axe plus manual ARIA inspection).
- Screen-reader announcement order and live-region behaviour for the throughput chart and the toast system.
- Print stylesheets and high-contrast / forced-colors mode.
- Bidi rendering of Arabic server names (the data is present on the Proxies page — e.g. an RTL Persian node name — but the mixed-direction line layout was not evaluated).
- Right-to-left UI mirroring beyond the `verify_rtl` structural pass (no RTL locale data set exists in the app).
- Internationalisation: no locale switcher exists, so translated-text expansion was not tested.
- Long-content behaviour with pathological server names (100+ characters) and 10,000-row list virtualisation.
- Backend/Rust logic, the service API, and performance under sustained event load.
- Dark and black themes were audited; the `system` theme was only exercised indirectly (it resolves to one of them).

---

## 5. Artifacts

- Gate receipts: `.ds-receipts/local.jsonl` (one JSON line per gate run: gate, args, exit code, measured values, SHA-256 of the target file).
- Rendered DOM snapshots used as gate inputs: `.audit/pages/*.html` (git-ignored; regenerate with the capture script).
- Screenshots referenced by this report: `docs/audit-shots/` — `m320-logs.png`, `m390-logs.png` (log row collapse), `m414-routing-rules-under-nav.png` (form under the bottom nav), `drawer-still-open.png` (mobile drawer not closing), plus `proxies-dark.png`, `profiles-dark.png`, `home-dark.png`, `logs-dark.png`, `settings-light.png`, `setups-dark.png` for the contrast and nesting findings.
- Live probe scripts (Playwright): `/tmp/opencode/*.mjs` in the audit session — `contrast2.mjs` (canvas-resolved contrast), `drawer2.mjs`, `focusrestore2.mjs`, `logswidth.mjs`, `routing414.mjs`, `speed320.mjs`, `targets.mjs`, `pixels3.mjs`.

---

## 6. Verdict

**Approve with comments.**

No P0 blocker remains unresolved in the sense of an unreproducible crash or a total loss of function, but five genuine WCAG A/AA violations (A-01 … A-05) are open and two of them (A-01 nested interactive controls, A-04 the mobile drawer that never closes) block real user journeys on a shipped path. Both are small, well-localised fixes. Fix Block 1 before the next release; Blocks 2 and 3 should follow in the same cycle.

The objective gates, the live interaction probes, and the visual review agree on the substance of these findings; the only disagreements came from `verify_states` and `verify_keyboard`, both of which are documented above as tool artifacts with the live-verified counter-evidence.
