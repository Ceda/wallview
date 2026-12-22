import { createHash } from "node:crypto";
import { globSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32 } from "node:zlib";
import { build } from "esbuild";
import { parseSync, Visitor } from "rolldown/utils";

const manifest = JSON.parse(readFileSync(resolve(import.meta.dirname, "../custom_components/wallview/manifest.json")));

const TAG = /\b(html|css|svg)`/g;

const squeeze = (text, kind) => {
  if (!kind || !text.includes("\n")) return text;
  if (kind === "css") return text.replace(/\s*\n\s*/g, " ").replace(/\s*([{};,])\s*/g, "$1");
  return text.replace(/>\s*\n\s*</g, "><").replace(/\s*\n\s*/g, " ");
};

const skipString = (src, i) => {
  const quote = src[i];
  for (let j = i + 1; j < src.length; j++) {
    if (src[j] === "\\") j++;
    else if (src[j] === quote) return j + 1;
  }
  throw new Error("unterminated string");
};

const expression = (src, i) => {
  let out = "";
  let depth = 0;
  while (i < src.length) {
    const c = src[i];
    if (c === "'" || c === '"') {
      const j = skipString(src, i);
      out += src.slice(i, j);
      i = j;
      continue;
    }
    if (c === "`") {
      const tagged = /\b(html|css|svg)$/.exec(out);
      const [text, j] = template(src, i + 1, tagged ? tagged[1] : null);
      out += "`" + text;
      i = j;
      continue;
    }
    if (c === "{") depth++;
    if (c === "}") {
      if (depth === 0) return [out + "}", i + 1];
      depth--;
    }
    out += c;
    i++;
  }
  throw new Error("unterminated expression");
};

const template = (src, i, kind) => {
  let out = "";
  let segment = "";
  while (i < src.length) {
    const c = src[i];
    if (c === "\\") {
      segment += c + src[i + 1];
      i += 2;
      continue;
    }
    if (c === "`") return [out + squeeze(segment, kind) + "`", i + 1];
    if (c === "$" && src[i + 1] === "{") {
      out += squeeze(segment, kind) + "${";
      segment = "";
      const [expr, j] = expression(src, i + 2);
      out += expr;
      i = j;
      continue;
    }
    segment += c;
    i++;
  }
  throw new Error("unterminated template");
};

export const minifyTemplates = (src) => {
  let out = "";
  let i = 0;
  for (;;) {
    TAG.lastIndex = i;
    const match = TAG.exec(src);
    if (!match) return out + src.slice(i);
    const start = match.index + match[0].length;
    out += src.slice(i, start);
    const [text, end] = template(src, start, match[1]);
    out += text;
    i = end;
  }
};

const OUT = resolve(import.meta.dirname, "../custom_components/wallview/frontend");
const separator = "\n\n\n";

function keyUses(path, source) {
  const { program, errors } = parseSync(path, source);
  if (errors.length) throw new Error(`${path}: ${errors[0].message}`);
  const uses = new Map();
  function record(name, start, end, literal) {
    if (!/^[a-zA-Z_$][a-zA-Z0-9_$]{3,}$/.test(name)) return;
    if (!uses.has(name)) uses.set(name, []);
    uses.get(name).push({ start, end, literal });
  }
  function literal(node) {
    if (node?.type === "Literal" && typeof node.value === "string") record(node.value, node.start, node.end, true);
  }
  new Visitor({
    MemberExpression({ object, property, computed, optional }) {
      if (computed || property.type !== "Identifier") return;
      if (source.slice(object.end, property.start) !== (optional ? "?." : ".")) return;
      record(property.name, optional ? property.start : object.end, property.end, false);
    },
    BinaryExpression({ left, right }) {
      literal(left);
      literal(right);
    },
    CallExpression({ callee, arguments: args }) {
      if (callee.type !== "Identifier" || callee.name !== "require") args.forEach(literal);
    },
    ConditionalExpression({ consequent, alternate }) {
      literal(consequent);
      literal(alternate);
    },
    SwitchCase({ test }) {
      literal(test);
    },
  }).visit(program);
  return uses;
}

function shareKeys(modules, specifier) {
  const savings = new Map();
  const uses = new Map();
  for (const [path, item] of modules) {
    uses.set(item, keyUses(path, item.browser));
    for (const [name, positions] of uses.get(item)) {
      let bytes = savings.get(name) ?? -name.length - 6;
      for (const { literal } of positions) bytes += literal ? name.length : name.length - 3;
      savings.set(name, bytes);
    }
  }
  const declarations = new Map();
  for (const [item, keys] of uses) {
    const edits = [];
    const imports = [];
    for (const [name, positions] of keys) {
      const id = "__wv_" + name;
      if (savings.get(name) <= 0 || item.browser.includes(id)) continue;
      declarations.set(id, `const ${id} = ${JSON.stringify(name)};\n`);
      imports.push(id);
      for (const { start, end, literal } of positions) edits.push([start, end, literal ? ` ${id} ` : `[${id}]`]);
    }
    for (const [start, end, text] of edits.sort((a, b) => b[0] - a[0])) {
      item.browser = item.browser.slice(0, start) + text + item.browser.slice(end);
    }
    if (specifier && imports.length) item.browser = `import { ${imports.join(", ")} } from "${specifier}";\n` + item.browser;
  }
  return [...declarations.values()].map(text => specifier ? "export " + text : text).join("");
}

export function sharePropertyNames(path, source) {
  const item = { browser: source };
  return shareKeys([[path, item]]) + item.browser;
}

function shareChunkKeys(sources, outputs) {
  const seen = new Set();
  for (const [index, { inputs }] of Object.values(outputs).entries()) {
    const modules = new Map();
    for (const file of Object.keys(inputs)) {
      const path = resolve(file);
      if (!sources.has(path) || seen.has(path)) continue;
      seen.add(path);
      modules.set(path, sources.get(path));
    }
    const specifier = `wallview-keys-${index}`;
    sources.set(resolve(specifier + ".ts"), { browser: shareKeys(modules, specifier) });
  }
}

function prepareSources() {
  const sources = new Map();
  const entries = [];
  let count = 0;
  for (const file of globSync("src/**/*.ts").sort()) {
    const source = minifyTemplates(readFileSync(file, "utf8"));
    const path = resolve(file);
    const panel = file === "src/panel-styles.ts";
    let browser = source.replace(/\bextends LitElement\b/g, "extends StyledElement");
    if (browser !== source) browser = 'import { StyledElement } from "wallview-styles";\n' + browser;
    let node = source;
    if (source.includes("css`")) {
      entries.push(`export * as s${entries.length} from "./${file}";`);
      if (panel) {
        node += '\nexport const collected = [panelStyles];';
        browser = `import { loadStyles } from "wallview-styles"; export const panelStyles = (await loadStyles())[${count++}];`;
      } else {
        let index = 0;
        node = 'export const collected = [];\n' +
          replaceStyles(source, text => `(collected[${index++}] = ${text})`);
        browser = replaceStyles(browser, () => String(count++));
        if (file === "src/tokens.ts") {
          browser = browser
            .replace(/^const vars = \[\n(?:  .*\n)+\]\.join\(""\);$/m, "")
            .replace(/^const glows = backdrop\.glows\.map\(\n(?:  .*\n)+\);$/m, "")
            .replace(/^const base = `linear-gradient[^\n]+`;$/m, "");
        }
      }
    }
    sources.set(path, { node, browser });
  }
  return { sources, entries, count };
}

function replaceStyles(source, replace) {
  let result = "";
  let start = 0;
  for (const match of source.matchAll(/\bcss`/g)) {
    const [, end] = template(source, match.index + 4, "css");
    result += source.slice(start, match.index) + replace(source.slice(match.index, end));
    start = end;
  }
  return result + source.slice(start);
}

function templates(sources, target) {
  return {
    name: "templates",
    setup(context) {
      context.onResolve({ filter: /^wallview-keys-\d+$/ }, ({ path }) => ({ path: resolve(path + ".ts") }));
      context.onResolve({ filter: /^wallview-styles$/ }, () => ({ path: resolve("style-loader.js") }));
      context.onLoad({ filter: /\.ts$/ }, ({ path }) => {
        if (sources.has(path)) return { contents: sources.get(path)[target], loader: "ts" };
      });
    },
  };
}

async function collectStyles({ sources, entries, count }) {
  const dir = mkdtempSync(join(process.cwd(), ".wallview-"));
  const outfile = join(dir, "styles.mjs");
  try {
    await build({
      stdin: { contents: entries.join("\n"), resolveDir: process.cwd() },
      plugins: [templates(sources, "node")],
      platform: "node",
      bundle: true,
      format: "esm",
      outfile,
    });
    const modules = await import(outfile);
    const sheets = entries.flatMap((_, i) => modules["s" + i].collected.map(sheet => sheet.cssText));
    if (sheets.length !== count || sheets.some(text => !text || text.includes(separator))) throw new Error("Expected static CSS templates");
    return sheets.join(separator) + "\n";
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export async function buildDashboard(outdir) {
  const prepared = prepareSources();
  const css = await collectStyles(prepared);
  const digest = createHash("sha256").update(css).digest();
  const filename = `wallview-${digest.toString("hex").slice(0, 16)}.css`;
  const options = {
    write: false,
    entryPoints: { wallview: "src/index.ts" },
    outdir,
    splitting: true,
    chunkNames: "wallview-[name]-[hash]",
    bundle: true,
    format: "esm",
    target: "es2022",
    minify: true,
    legalComments: "eof",
    charset: "utf8",
    plugins: [templates(prepared.sources, "browser")],
    define: {
      __WALLVIEW_VERSION__: JSON.stringify(manifest.version),
      __STYLE_FILE__: JSON.stringify(filename),
      __STYLE_SEPARATOR__: JSON.stringify(separator),
      __STYLE_COUNT__: String(prepared.count),
      __STYLE_LENGTH__: String(Buffer.byteLength(css)),
      __STYLE_CRC__: String(crc32(css)),
      __STYLE_INTEGRITY__: JSON.stringify("sha256-" + digest.toString("base64")),
    },
  };
  const { metafile } = await build({ ...options, metafile: true, logLevel: "silent" });
  shareChunkKeys(prepared.sources, metafile.outputs);
  const result = await build({ ...options, logLevel: "info" });
  for (const file of readdirSync(outdir)) {
    if (/^wallview(?:-.*)?\.(js|css)$/.test(file)) rmSync(join(outdir, file));
  }
  writeFileSync(join(outdir, filename), css);
  for (const file of result.outputFiles) writeFileSync(file.path, file.contents);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await buildDashboard(OUT);
