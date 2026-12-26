// Writes `src-tauri/src/app_core/client_support.json` from the data of
// caniemail.com: `npm run update-client-support`.
//
// `html_features.rs` finds the keys, such as "property:gap", in an email.

import { writeFile } from "node:fs/promises";

const DATA_URL = "https://www.caniemail.com/api/data.json";
const LICENSE_URL =
  "https://raw.githubusercontent.com/hteumeuleu/caniemail/main/LICENSE";
const OUTPUT = new URL(
  "../src-tauri/src/app_core/client_support.json",
  import.meta.url,
);

/**
 * Leaves out Windows Mail, which Microsoft retired, and Gmail's mobile website,
 * which was last tested in 2020 and is listed as ignoring every `<style>`.
 */
const CLIENTS = {
  gmail: {
    name: "Gmail",
    platforms: { "desktop-webmail": "web", ios: "iOS", android: "Android" },
  },
  outlook: {
    name: "Outlook",
    platforms: {
      windows: "classic Windows",
      macos: "Mac",
      "outlook-com": "web",
      ios: "iOS",
      android: "Android",
    },
  },
  "apple-mail": { name: "Apple Mail", platforms: { macos: "Mac", ios: "iOS" } },
};

/** Losing these changes nothing that a reader of the email would notice. */
const HARMLESS = new Set([
  "css-color-scheme",
  "css-cursor",
  "css-font-kerning",
  "css-hyphenate-character",
  "css-hyphenate-limit-chars",
  "css-hyphens",
  "css-orphans",
  "css-pseudo-class-active",
  "css-pseudo-class-focus",
  "css-pseudo-class-focus-visible",
  "css-pseudo-class-focus-within",
  "css-pseudo-class-link",
  "css-pseudo-class-visited",
  "css-resize",
  "css-sytem-ui",
  "css-text-decoration-skip-ink",
  "css-user-select",
  "css-widows",
  "html-abbr",
  "html-acronym",
  "html-aria-describedby",
  "html-aria-hidden",
  "html-aria-label",
  "html-aria-labelledby",
  "html-aria-live",
  "html-bdi",
  "html-body",
  "html-doctype",
  "html-loading-attribute",
  "html-meta-color-scheme",
  "html-required",
  "html-role",
  "html-target",
  "html-wbr",
]);

/**
 * Not found in an email. Resets and hacks for one client use the attribute and
 * universal selectors in almost every template, so they would always show.
 */
const NOT_FOUND = new Set([
  "amp",
  "bimi",
  "css-nesting",
  "css-selector-attribute",
  "css-selector-chaining",
  "css-selector-universal",
  "html-anchor-links",
  "html-style",
  "image-apng",
  "image-hdr",
]);

const properties = (...names) => names.map((name) => `property:${name}`);
const elements = (...names) => names.map((name) => `element:${name}`);
const sides = (...names) =>
  properties(...names.flatMap((name) => [`${name}-start`, `${name}-end`]));

/** The keys of features that `keysOf` cannot read from the slug. */
const KEYS = {
  "css-at-media-device-pixel-ratio": ["media:-webkit-device-pixel-ratio"],
  "css-at-media-hover": ["media:hover", "media:any-hover"],
  "css-at-media-orientation": ["media:orientation"],
  "css-at-media-prefers-color-scheme": ["media:prefers-color-scheme"],
  "css-at-media-prefers-reduced-motion": ["media:prefers-reduced-motion"],
  "css-block-inline-size": properties("block-size", "inline-size"),
  "css-border-inline-block-individual": sides("border-inline", "border-block"),
  "css-border-inline-block-longhand": properties(
    ...["inline", "block"].flatMap((axis) =>
      ["width", "style", "color"].map((part) => `border-${axis}-${part}`),
    ),
  ),
  "css-border-inline-block": properties("border-inline", "border-block"),
  "css-border-radius-logical": properties(
    "border-start-start-radius",
    "border-start-end-radius",
    "border-end-start-radius",
    "border-end-end-radius",
  ),
  "css-column-layout-properties": properties(
    "columns",
    "column-width",
    "column-rule",
    "column-span",
    "column-fill",
  ),
  "css-conic-gradient": ["function:conic-gradient"],
  "css-display-flex": ["value:display:flex", "value:display:inline-flex"],
  "css-display-grid": ["value:display:grid", "value:display:inline-grid"],
  "css-display-none": ["value:display:none"],
  "css-flex-direction": ["value:flex-direction:column"],
  "css-flex-wrap": ["value:flex-wrap:wrap"],
  "css-gap": properties("gap", "column-gap", "row-gap"),
  "css-grid-template": properties(
    "grid-template",
    "grid-template-areas",
    "grid-template-columns",
    "grid-template-rows",
  ),
  "css-inert-attribute": ["attribute:inert"],
  "css-intrinsic-size": [
    "word:fit-content",
    "word:min-content",
    "word:max-content",
  ],
  "css-left-right-top-bottom": properties("left", "right", "top", "bottom"),
  "css-linear-gradient": ["function:linear-gradient"],
  "css-margin-block-start-end": sides("margin-block"),
  "css-margin-inline-block": properties("margin-inline", "margin-block"),
  "css-margin-inline-start-end": sides("margin-inline"),
  "css-modern-color": ["lch", "oklch", "lab", "oklab"].map(
    (name) => `function:${name}`,
  ),
  "css-padding-block-start-end": sides("padding-block"),
  "css-padding-inline-block": properties("padding-inline", "padding-block"),
  "css-padding-inline-start-end": sides("padding-inline"),
  "css-radial-gradient": ["function:radial-gradient"],
  "css-rgb": ["function:rgb"],
  "css-rgba": ["function:rgba"],
  "css-scroll-snap": properties("scroll-snap-type", "scroll-snap-align"),
  "css-selector-adjacent-sibling": ["selector:+"],
  "css-selector-child": ["selector:>"],
  "css-selector-general-sibling": ["selector:~"],
  "css-unit-calc": ["function:calc"],
  "css-unit-initial": ["word:initial"],
  "css-variables": ["function:var"],
  "html-background": ["attribute:background"],
  "html-button-reset": ["type:button:reset"],
  "html-button-submit": ["type:button:submit"],
  "html-command-attribute": ["attribute:command"],
  "html-hidden": ["attribute:hidden"],
  "html-image-maps": elements("map"),
  "html-link": ["link:stylesheet"],
  "html-popover": ["attribute:popover"],
  "html-semantics": elements(
    "article",
    "aside",
    "details",
    "figcaption",
    "figure",
    "footer",
    "header",
    "main",
    "mark",
    "nav",
    "section",
    "summary",
    "time",
  ),
  "html-srcset": ["attribute:srcset"],
  "image-base64": ["image:base64"],
  "image-heif": ["image:heif", "image:heic"],
  "image-tiff": ["image:tiff", "image:tif"],
};

function keysOf(slug) {
  if (KEYS[slug]) return KEYS[slug];
  const rules = [
    [/^css-at-([a-z-]+)$/, "at"],
    [/^css-pseudo-(?:class|element)-([a-z-]+)$/, "pseudo"],
    [/^css-function-([a-z-]+)$/, "function"],
    [/^css-unit-([a-z]+)$/, "unit"],
    [/^css-([a-z-]+)$/, "property"],
    [/^html-input-([a-z]+)$/, "type:input"],
    [/^html-([a-z]+)$/, "element"],
    [/^image-([a-z0-9]+)$/, "image"],
  ];
  for (const [pattern, kind] of rules) {
    const match = slug.match(pattern);
    if (match) return [`${kind}:${match[1]}`];
  }
  throw new Error(`No key for ${slug}. Add it to KEYS.`);
}

const WITHOUT = "Check that the email still works without it.";
const LAYOUT = "Lay the email out with tables, which every client supports.";
const INLINE =
  "Put the styles that matter in style attributes, so the email still works without this rule.";
const PLAIN_VALUE =
  "Put a plain value, such as pixels or a hex color, in a declaration before it.";
const PHYSICAL = "Use the left, right, top, bottom, width, or height version.";
const FORM = "Link to a web page that has the form.";
const MEDIA = "Show an image that links to a web page with it.";
const IMAGE = "Use a PNG or JPG image.";

/** How to fix the features that `ADVICE_BY_KIND` is too general for. */
const ADVICE = [
  [
    /^css-(display-(flex|grid)|flex-|grid-|gap|align-|justify-|column-)/,
    LAYOUT,
  ],
  [/^css-(position|inset|left-right|z-index|float|clear)/, LAYOUT],
  [
    /(inline|block)-(size|start|block)|-(inline|block)-size|radius-logical/,
    PHYSICAL,
  ],
  [
    /^css-background-/,
    "Set a background color too, so the text stays readable.",
  ],
  [
    /^css-at-font-face/,
    "Name a common font, such as Arial, after the web font.",
  ],
  [/^css-at-import/, "Put the CSS itself in a <style> element."],
  [/^css-at-keyframes/, WITHOUT],
  [/^css-variables/, "Write the value itself in place of the variable."],
  [/^html-(input|button|form|select|textarea)/, FORM],
  [/^html-(video|audio|object)/, MEDIA],
  [/^html-svg/, IMAGE],
  [/^html-link/, "Put the CSS in a <style> element or in style attributes."],
  [/^html-hidden/, "Leave the content out. These clients show it."],
  [/^html-semantics/, "Put the styles on a <div> or a table cell."],
  [/^html-(srcset|picture)/, "Set an <img> src that looks right on its own."],
  [/^image-base64/, "Attach the image and link to it with cid:, or host it."],
];

/** By the part of the key before the ":". */
const ADVICE_BY_KIND = {
  at: INLINE,
  media: INLINE,
  pseudo: INLINE,
  selector: INLINE,
  function: PLAIN_VALUE,
  unit: PLAIN_VALUE,
  word: PLAIN_VALUE,
  image: IMAGE,
};

function adviceFor(slug) {
  for (const [pattern, advice] of ADVICE) {
    if (pattern.test(slug)) return advice;
  }
  const [kind] = keysOf(slug)[0].split(":");
  return ADVICE_BY_KIND[kind] ?? WITHOUT;
}

function isUnsupported(versions) {
  return Object.values(versions ?? {})
    .at(-1)
    ?.startsWith("n");
}

/** Such as "Outlook (classic Windows, Mac)", or "Gmail" for all of Gmail. */
function unsupportedIn(stats) {
  const clients = [];
  for (const [id, { name, platforms }] of Object.entries(CLIENTS)) {
    const ids = Object.keys(platforms);
    const missing = ids.filter((it) => isUnsupported(stats[id]?.[it]));
    if (missing.length === 0) continue;
    const names = missing.map((it) => platforms[it]).join(", ");
    clients.push(missing.length === ids.length ? name : `${name} (${names})`);
  }
  return clients;
}

async function download(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url} replied ${response.status}`);
  return response;
}

/**
 * The feed lists versions from oldest to newest. A plain `JSON.parse` would move
 * keys that are whole numbers, such as "16", to the front.
 */
function parseInOrder(json) {
  return JSON.parse(json.replace(/"(\d+)":/g, '"v$1":'));
}

const feed = await (await download(DATA_URL)).text();
const { data, last_update_date } = parseInOrder(feed);
const license = await (await download(LICENSE_URL)).text();
const features = data
  .filter(({ slug }) => !HARMLESS.has(slug) && !NOT_FOUND.has(slug))
  .filter(({ stats }) => unsupportedIn(stats).length > 0)
  .map(({ slug, title, url, stats }) => ({
    title: title.trim(),
    url,
    advice: adviceFor(slug),
    keys: keysOf(slug),
    unsupported: unsupportedIn(stats),
  }));

const updated = last_update_date.slice(0, 10);
const output = { license: license.trim(), updated, features };
await writeFile(OUTPUT, `${JSON.stringify(output, null, 2)}\n`);
console.log(`${features.length} features, updated ${updated}`);
