#!/usr/bin/env node
/**
 * Design lint for the Lumina frontend.
 *
 * Two rules, both taken from the house rules in AGENTS.md:
 *
 *   1. No hard-coded colours in application code. Colours live in the
 *      token file (src/index.css) and are referenced by semantic name.
 *      The vendored shadcn components under src/components/ui are exempt:
 *      they are upstream files we do not restyle.
 *   2. No emoji used as icons or decoration.
 *
 * Run with: pnpm run lint:design
 */

import { readdirSync, readFileSync, statSync } from "node:fs";
import { join, relative } from "node:path";
import process from "node:process";

const ROOT = new URL("..", import.meta.url).pathname;
const SRC = join(ROOT, "src");

/** Files that are allowed to hold raw colour values. */
const EXEMPT_FILES = new Set([join(SRC, "index.css")]);
/** Directories that are exempt from the colour rule. */
const EXEMPT_DIRS = [join(SRC, "components", "ui")];

const COLOUR_PATTERNS = [
  { re: /#[0-9a-fA-F]{3,8}\b/g, name: "hex colour" },
  { re: /\brgba?\(/g, name: "rgb colour" },
  { re: /\bhsla?\(/g, name: "hsl colour" },
];

/**
 * Emoji and pictographs, excluding the variation selector that follows
 * them. Ranges cover the blocks that show up in real source files.
 */
const EMOJI_RE =
  /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}\u{2B00}-\u{2BFF}\u{FE0F}\u{1F1E6}-\u{1F1FF}\u{E0020}-\u{E007F}]/u;

const EXTENSIONS = new Set([".ts", ".tsx", ".js", ".jsx", ".css"]);

function walk(dir) {
  const out = [];
  for (const entry of readdirSync(dir)) {
    const full = join(dir, entry);
    const info = statSync(full);
    if (info.isDirectory()) out.push(...walk(full));
    else if (EXTENSIONS.has(full.slice(full.lastIndexOf(".")))) out.push(full);
  }
  return out;
}

function isExempt(file) {
  if (EXEMPT_FILES.has(file)) return true;
  return EXEMPT_DIRS.some((dir) => file.startsWith(dir + "/"));
}

const findings = [];

for (const file of walk(SRC)) {
  const rel = relative(ROOT, file);
  const lines = readFileSync(file, "utf8").split("\n");

  lines.forEach((line, i) => {
    const trimmed = line.trim();
    if (trimmed.startsWith("//") || trimmed.startsWith("*")) return;
    // A line may opt out with a `lint:ignore` marker.
    if (line.includes("lint:ignore")) return;

    if (!isExempt(file)) {
      for (const { re, name } of COLOUR_PATTERNS) {
        re.lastIndex = 0;
        const match = re.exec(line);
        if (match) {
          findings.push({
            rel,
            line: i + 1,
            rule: "hardcoded-colour",
            detail: `${name} ${match[0]} — use a token from src/index.css`,
          });
          break;
        }
      }
    }

    if (EMOJI_RE.test(line)) {
      const match = line.match(EMOJI_RE);
      findings.push({
        rel,
        line: i + 1,
        rule: "emoji",
        detail: `emoji ${JSON.stringify(match[0])} — use a Lucide icon instead`,
      });
    }
  });
}

if (findings.length === 0) {
  console.log("lint:design — no findings");
  process.exit(0);
}

for (const f of findings) {
  console.log(`${f.rel}:${f.line}  ${f.rule}  ${f.detail}`);
}
console.log(`\nlint:design — ${findings.length} finding(s)`);
process.exit(1);
