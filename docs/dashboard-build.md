# Dashboard build

Run these commands from `frontend/` with Node 26 and the locked dependencies installed.

```sh
npm run check
npm test
npm run build
node size.mjs
```

Include the generated files and deletions under `custom_components/wallview/frontend/` with source changes. HACS installs this directory as part of the integration. Home Assistant serves the entire directory under a path derived from the integration version and the digest of `wallview.js`. A stylesheet change updates its filename, the importing chunk and the entry module. The build preserves the font, its license and the artwork.

## Repeated property names

The browser build uses Rolldown’s TypeScript parser to find repeated property accesses in each source module. For names of six or more characters used at least four times, it shares a local string constant that esbuild can shorten. For example, `item?.actionName()` becomes `item?.[key]()` with `key` set to `"actionName"`. This preserves Home Assistant field names, receiver binding and optional calls. Computed keys, declarations, template text and private fields stay unchanged.

## Shadow DOM styles

The build reads a sorted snapshot of the TypeScript sources. It bundles the modules containing Lit CSS templates for Node in a temporary directory, imports them to collect the CSS text including token values and interpolations, then removes the directory. These modules must be safe to import without a browser. Keep CSS templates static and use the literal Lit tag `css`. The panel exports one composed `panelStyles` result. The build drops the private token calculations for `vars`, `glows` and `base` from the browser copy after resolving the styles. Check that the generated JavaScript stays free of those calculations when refactoring tokens.

The browser bundle uses indices into one local CSS file named with the first 16 hex digits of its SHA-256 digest. Three newlines separate sheets. The file contains rules for separate shadow roots and must never be applied as a document stylesheet.

Registering the custom elements makes no stylesheet request. The first card, view or detail waits for a shared fetch before rendering controls. The lazy panel module waits before defining its implementation. Fetch receives the full SHA-256 integrity value. The loader independently checks the byte length and CRC-32 of the response before UTF-8 decoding, then verifies the sheet count and rejects empty sheets. This works on HTTP origins without Web Crypto. CRC-32 detects accidental damage and does not authenticate content. Lit adopts the results in static styles order and shares constructed sheets where supported.

A ten-second deadline covers both the request and body read. On timeout the loader aborts the request and discards late results. Failed Lit updates finish with rendering suppressed. The next update, reconnect or new consumer can initiate one shared retry per document. Success wakes other connected elements that failed earlier. After two failed requests a manual reload is needed. A standalone stylesheet failure never reloads Home Assistant. The panel shell, stale module check and failed chunk imports share one automatic reload per build per tab through session storage. If storage is unavailable they skip automatic reload.

The JavaScript limits remain 80 KiB eager and 164 KiB total. The size report also lists uncompressed CSS bytes, eager JavaScript plus CSS, that subtotal with panel JavaScript, and all JavaScript plus CSS. These figures exclude fonts and artwork. Build tests exercise emitted modules in temporary directories, including delayed, corrupt and stalled responses, lock recovery, shared reload protection, identical rebuilds and a same-length CSS-only edit.
