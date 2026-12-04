# AGENTS.md

## IMPORTANT RULES (DO NOT MODIFY)
- Always commit completed tasks automatically.

## Frontend

The interface is a React 19 + Tailwind v4 app built on shadcn/ui (Radix base,
`nova` style). Components live in `src/components/ui` and are added with the
CLI, never hand-written:

```bash
pnpm dlx shadcn@latest add <component>
```

Rules for working in this codebase:

- Use the semantic tokens from `src/index.css` (`bg-card`, `text-muted-foreground`,
  `border-hairline`, `text-success`, …). Never hard-code colours.
- The four themes (`system`, `dark`, `light`, `black`) are token sets on the
  `html` element. `applyThemeClass` in `src/store/useLuminaStore.tsx` owns which
  class is applied.
- Shared page pieces live in `src/components`: `PageHeader`, `AppShell`,
  `TunnelGauge`, `ThroughputChart`, `SelectField`, `UsageMeter`, `ProtocolBadge`.
- The service API is unchanged. All backend calls go through `src/lib/tauri.ts`
  and the store in `src/store/useLuminaStore.tsx`.

## After every round

Rebuild and install the desktop app so the change is live on the machine:

```bash
bash scripts/update-lumina.sh
```

It builds the frontend, builds the release binaries, installs them over the
running build, and restarts both the app and the background service.
