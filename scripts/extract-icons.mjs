// Extracts the lucide icon geometry used by the interface into a Rust file,
// so the native client draws the same marks as the web one.
//
// Usage: node scripts/extract-icons.mjs

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const icons = [
  "activity", "alert-circle", "arrow-down", "arrow-right", "arrow-up",
  "arrow-up-down", "ban", "chart-no-axes-combined", "check", "chevron-down",
  "chevron-left", "chevron-right", "chevron-up", "chevrons-up-down", "circle",
  "circle-dot", "clock-3", "copy", "cpu", "download", "eye", "eye-off",
  "file-text", "filter", "folder-sync", "gauge", "globe", "hard-drive",
  "info", "key", "link-2", "list", "loader-2", "lock", "memory-stick",
  "menu", "monitor", "more-horizontal", "network", "pause", "pencil",
  "play", "plug", "plus", "power", "qr-code", "radio", "refresh-cw", "rotate-cw",
  "route", "scroll-text", "search", "server", "server-crash", "settings", "settings-2",
  "share-2", "shield-alert", "shield-check", "signal", "sliders-horizontal",
  "square", "star", "terminal", "timer", "trash", "trash-2", "upload",
  "users", "waypoints", "wifi", "workflow", "x", "zap",
];

const dir = "node_modules/lucide-react/dist/esm/icons";

function kebabToPascal(name) {
  return name
    .split("-")
    .map((part) => part.charAt(0).toUpperCase() + part.slice(1))
    .join("");
}

function attribute(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

// The icon modules are JavaScript, so the nodes are read out of the source
// instead of being imported.
function readNodes(source) {
  const body = source.match(/const __iconNode = \[([\s\S]*?)\];/);
  if (!body) {
    throw new Error("cannot read the icon nodes");
  }
  const nodes = [];
  const nodePattern = /\[\s*"([a-zA-Z]+)",\s*\{([\s\S]*?)\}\s*\]/g;
  let match;
  while ((match = nodePattern.exec(body[1])) !== null) {
    const tag = match[1];
    const attrs = [];
    const attrPattern = /([a-zA-Z]+):\s*"((?:[^"\\]|\\.)*)"/g;
    let attr;
    while ((attr = attrPattern.exec(match[2])) !== null) {
      if (attr[1] === "key") continue;
      attrs.push(attr[1] + '="' + attribute(attr[2]) + '"');
    }
    nodes.push("<" + tag + " " + attrs.join(" ") + "/>");
  }
  return nodes.join("");
}

const entries = [];
for (const name of icons) {
  const file = join(dir, name + ".js");
  let source;
  try {
    source = readFileSync(file, "utf8");
  } catch {
    console.error("missing icon: " + name);
    process.exit(1);
  }
  if (!source.includes("const __iconNode")) {
    const start = source.indexOf("./") + 2;
    const alias = source.slice(start, source.indexOf(".js", start));
    source = readFileSync(join(dir, alias + ".js"), "utf8");
  }
  entries.push({ name, pascal: kebabToPascal(name), body: readNodes(source) });
}

const lines = [];
lines.push("// The lucide marks the interface draws, extracted from the lucide-react");
lines.push("// package by scripts/extract-icons.mjs. Every mark is a 24 by 24 outline");
lines.push("// drawing, the way the web interface draws it.");
lines.push("");
lines.push("use gpui::Rgba;");
lines.push("");
lines.push("/// The marks of the interface.");
lines.push("#[derive(Clone, Copy, PartialEq, Eq, Debug)]");
lines.push("pub enum Icon {");
for (const e of entries) lines.push("    " + e.pascal + ",");
lines.push("}");
lines.push("");
lines.push("impl Icon {");
lines.push("    /// The name of the mark, as lucide knows it.");
lines.push("    pub fn name(self) -> &'static str {");
lines.push("        match self {");
for (const e of entries) lines.push("            Icon::" + e.pascal + " => " + JSON.stringify(e.name) + ",");
lines.push("        }");
lines.push("    }");
lines.push("");
lines.push("    /// The geometry of the mark, as SVG nodes.");
lines.push("    pub fn body(self) -> &'static str {");
lines.push("        match self {");
for (const e of entries) lines.push("            Icon::" + e.pascal + " => " + JSON.stringify(e.body) + ",");
lines.push("        }");
lines.push("    }");
lines.push("");
lines.push("    /// The mark as an SVG document, ready to be handed to the renderer.");
lines.push("    pub fn svg(self, size: f32, color: Rgba) -> String {");
lines.push("        let (r, g, b) = (color.r, color.g, color.b);");
lines.push("        format!(");
lines.push("            \"<svg xmlns='http://www.w3.org/2000/svg' width='{size}' height='{size}' \\");
lines.push("             viewBox='0 0 24 24' fill='none' stroke='rgb({r},{g},{b})' stroke-width='2' \\");
lines.push("             stroke-linecap='round' stroke-linejoin='round'>{}</svg>\",");
lines.push("            self.body()");
lines.push("        )");
lines.push("    }");
lines.push("}");
lines.push("");

writeFileSync("crates/lumina-gui/src/ui/icons.rs", lines.join("\n"));
console.log("wrote " + entries.length + " icons");
