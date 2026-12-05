// RAWmakase's Fuji-ish film looks, regenerated as text.
//
// The Fuji-ish renderings (src-tauri/engine/src/rm_film_looks.rs) are
// RAWmakase's assets/looks/fuji-ish: look files, each an HSV table and tone
// curves fitted to a Fujifilm X100F's or X100VI's film simulations, the
// exposure offsets of the Fujifilm bodies whose JPEGs sit above the X100F's,
// and the colour corrections of other makes' bodies measured against a
// Fujifilm (crates/rawmakase-model/src/camera_profiles/film_looks.rs,
// `EXPOSURE` and `MATRIX`). This
// script writes them into one table from one RAWmakase release, as
// scripts/rawmakase-cameras.mjs writes the camera table (DEC-34):
//
//   * one source version at a time, named on the table's "# Source:" line;
//   * the rows are generated, never edited by hand;
//   * check:sources warns when RAWmakase releases past the version named;
//   * edits saved before the baseline rule (mods/highlight_rule.rs) keep the
//     exposure offsets of EDITS_BEFORE, on "before" lines.
//
// Each look's curves' points are kept as written. Its HSV table (Adobe's base
// 85 over zlib in the look file, `crs:Table_<id>`) is expanded here and kept
// in a binary file beside the table, as fixed point: hue shifts in 1/64ths of
// a degree, saturation and value scales in 1/4096ths (`HUE_STEPS`,
// `SCALE_STEPS`), each node stored as its difference from what its
// neighbours predict, high bytes first, then low bytes. The text table cost
// 0.64 MB compressed in every installer; this is under a third of that, and
// the rounding (at most 1/128 of a degree, 1/8192 of a scale) moved no pixel
// of any look on five test RAWs by more than 0.02 ΔE00. No exceptions list: the looks are fitted as a whole, so a value of
// ours that differs from theirs would be a different look. Anything in a look
// file this table has no column for stops the script, so a new kind of
// setting is read by a person rather than dropped. The table's other comments
// are ours and kept as they are.
//
// Run:  node scripts/rawmakase-film-looks.mjs <release tag, or full commit>
//       e.g. node scripts/rawmakase-film-looks.mjs v0.11.0
// Test: node scripts/test-rawmakase-film-looks.mjs

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { inflateSync } from 'node:zlib';

import { releases } from './rawmakase-cameras.mjs';

export const LIST_PATH = 'crates/rawmakase-model/src/camera_profiles/film_looks.rs';
export const LOOKS_DIR = 'assets/looks/fuji-ish';
export const TABLE = 'src-tauri/engine/src/rm_film_looks.tsv';
/** The looks' HSV tables, in the table's order (`encodeTables`). */
export const TABLES = 'src-tauri/engine/src/rm_film_looks.bin';

/** The group every look is listed under, which the interface names too. */
export const GROUP = 'Fuji-ish';
/** The base every look names: RAWmakase's, which the app's DNG Standard stands in for. */
export const BASE = 'RAWmakase Standard';
/** The cameras RAWmakase measured the looks on; the table records each look's. */
export const CAMERAS = ['X100F', 'X100VI'];
/**
 * What every look's file says of itself, but for the camera it was measured
 * on. The interface shows it beside the looks (src/argentum/locales/en.json
 * `rawToneFujiTip`): a change here is a change there, so a new text or camera
 * stops the script until both are updated.
 */
export const description = (camera) =>
  `Measured by RAWmakase from a Fujifilm ${camera}'s own RAW conversion. Not made, affiliated with or endorsed by Fujifilm; the film names are FUJIFILM Corporation's trademarks, used only to say which camera setting this resembles.`;

/** The HSV table every look has: 72 hues, 8 saturations, 8 values, value sRGB-encoded. */
export const TABLE_DIMS = [72, 8, 8];
/** Fixed-point steps per degree of hue shift and per unit of saturation or value scale. */
export const HUE_STEPS = 64;
export const SCALE_STEPS = 4096;
/** The binary file's first bytes, and its layout's version. */
export const MAGIC = 'AgFL';
export const VERSION = 1;

/** Attributes a look file may carry that say nothing about how it renders. */
const META = [
  'PresetType',
  'UUID',
  'SupportsAmount',
  'SupportsColor',
  'SupportsMonochrome',
  'SupportsHighDynamicRange',
  'SupportsNormalDynamicRange',
  'SupportsSceneReferred',
  'SupportsOutputReferred',
  'CameraProfile',
  'Copyright',
  'Version',
  'ProcessVersion',
  'LookTable',
];
const CURVES = ['ToneCurvePV2012', 'ToneCurvePV2012Red', 'ToneCurvePV2012Green', 'ToneCurvePV2012Blue'];
const LABELS = ['Name', 'Group', 'Description'];

/**
 * The looks, offsets and corrections film_looks.rs lists: `FILES` (name and
 * file, in its order), `EXPOSURE` (body and EV) and `MATRIX` (make, body and
 * a 3 x 3 in XYZ, row by row; an empty list where it has none). A list that
 * is missing or empty stops here, so a change of layout is read by a person.
 */
export function parseList(rust) {
  const block = (name) => {
    const m = new RegExp(`const ${name}: [^=]*= [^\\[]*\\[([\\s\\S]*?)\\];`).exec(rust);
    if (!m) throw new Error(`film_looks.rs has no ${name} list: read its layout before regenerating`);
    return m[1];
  };
  const files = [...block('FILES').matchAll(/"([^"]+)"\s*=>\s*"([^"]+\.xmp)"/g)].map((m) => ({
    name: m[1],
    file: m[2],
  }));
  const exposure = [...block('EXPOSURE').matchAll(/\("([^"]+)",\s*(-?[0-9.]+)\)/g)].map((m) => ({
    model: m[1],
    ev: m[2],
  }));
  if (files.length === 0 || exposure.length === 0) {
    throw new Error('film_looks.rs lists no looks or no exposure offsets: read its layout before regenerating');
  }
  const number = '(-?[0-9.]+)';
  const row = `\\[\\s*${number},\\s*${number},\\s*${number},?\\s*\\]`;
  const matrix = /const MATRIX:/.test(rust)
    ? [
        ...block('MATRIX').matchAll(
          new RegExp(`\\(\\s*"([^"]+)",\\s*"([^"]+)",\\s*\\[\\s*${row},\\s*${row},\\s*${row},?\\s*\\],?\\s*\\)`, 'g'),
        ),
      ].map((m) => ({ make: m[1], model: m[2], values: m.slice(3, 12) }))
    : [];
  if (/const MATRIX:/.test(rust) && matrix.length === 0) {
    throw new Error('film_looks.rs lists no colour corrections: read its layout before regenerating');
  }
  return { files, exposure, matrix };
}

/** XML's five escapes, as RAWmakase's writer uses them. */
const unescape = (text) =>
  text
    .replaceAll('&quot;', '"')
    .replaceAll('&apos;', "'")
    .replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>')
    .replaceAll('&amp;', '&');

/**
 * One look file: its name, table and curves, checked against everything this
 * table assumes. `listed` is the name film_looks.rs gives it.
 *
 * Not an XML parser: the files are RAWmakase's own writer's, one
 * rdf:Description of crs: attributes and elements; anything else stops here.
 */
export function parseLook(xmp, listed) {
  const where = `the ${listed} look`;
  const open = /<rdf:Description\b([^>]*)>/.exec(xmp);
  if (!open) throw new Error(`${where} has no rdf:Description`);
  const attrs = new Map();
  for (const m of open[1].matchAll(/([\w:]+)="([^"]*)"/g)) {
    if (m[1] === 'rdf:about' || m[1].startsWith('xmlns:')) continue;
    if (!m[1].startsWith('crs:')) throw new Error(`${where} has an attribute ${m[1]} outside crs:`);
    attrs.set(m[1].slice(4), unescape(m[2]));
  }
  const id = attrs.get('LookTable');
  if (!/^[0-9A-F]{32}$/i.test(id ?? '')) throw new Error(`${where} names no LookTable`);
  for (const key of attrs.keys()) {
    if (!META.includes(key) && key !== `Table_${id}`) {
      throw new Error(`${where} carries crs:${key}, which this table has no column for: read it before regenerating`);
    }
  }
  const expect = (key, value) => {
    if (attrs.get(key) !== value) throw new Error(`${where} has crs:${key}="${attrs.get(key)}", not "${value}"`);
  };
  expect('PresetType', 'Look');
  expect('CameraProfile', BASE);
  const table = attrs.get(`Table_${id}`);
  if (!table) throw new Error(`${where}'s LookTable is not in the file`);

  const body = xmp.slice(open.index + open[0].length, xmp.indexOf('</rdf:Description>'));
  const labels = {};
  const curves = {};
  for (const m of body.matchAll(/<crs:(\w+)>([\s\S]*?)<\/crs:\1>/g)) {
    const [, key, inner] = m;
    if (LABELS.includes(key)) {
      const li = /<rdf:li[^>]*>([\s\S]*?)<\/rdf:li>/.exec(inner);
      labels[key] = li ? unescape(li[1]).trim() : '';
    } else if (CURVES.includes(key)) {
      curves[key] = [...inner.matchAll(/<rdf:li>([^<]*)<\/rdf:li>/g)].map((p) => {
        const xy = p[1].split(',').map((v) => v.trim());
        if (xy.length !== 2 || xy.some((v) => !/^\d+(\.\d+)?$/.test(v))) {
          throw new Error(`${where}'s ${key} has a point "${p[1]}"`);
        }
        return xy.join(',');
      });
      if (curves[key].length < 2) throw new Error(`${where}'s ${key} has fewer than two points`);
    } else {
      throw new Error(`${where} has a crs:${key} element, which this table has no column for`);
    }
  }
  if (labels.Name !== listed) throw new Error(`${where}'s file calls it "${labels.Name}"`);
  if (labels.Group !== GROUP) throw new Error(`${where} is in group "${labels.Group}", not "${GROUP}"`);
  const camera = CAMERAS.find((c) => labels.Description === description(c));
  if (!camera) {
    throw new Error(`${where}'s description changed: update rawToneFujiTip in en.json and the script, then regenerate`);
  }
  if (!curves.ToneCurvePV2012) throw new Error(`${where} has no tone curve`);
  return { name: listed, camera, table: table.replace(/\s+/g, ''), curves };
}

const ALPHABET = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?`'|()[]{}@%$#";

/**
 * A table attribute's bytes: Adobe's base 85 over zlib, the expanded length
 * first (RAWmakase enhanced.rs `expand`).
 */
export function expand(text) {
  if (text.length % 5 === 1) throw new Error('truncated base 85 table');
  const compressed = [];
  for (let at = 0; at < text.length; at += 5) {
    const chunk = text.slice(at, at + 5);
    let value = 0;
    let power = 1;
    for (const c of chunk) {
      const digit = ALPHABET.indexOf(c);
      if (digit < 0) throw new Error(`"${c}" is not a base 85 digit`);
      value += digit * power;
      power *= 85;
    }
    if (value > 0xffffffff) throw new Error('base 85 overflow');
    for (let k = 0; k < chunk.length - 1; k++) compressed.push(Math.floor(value / 256 ** k) % 256);
  }
  const bytes = Buffer.from(compressed);
  const expected = bytes.readUInt32LE(0);
  const data = inflateSync(bytes.subarray(4));
  if (data.length !== expected) throw new Error(`the table expands to ${data.length} bytes, not ${expected}`);
  return data;
}

/**
 * The expanded table's header, checked against what the engine reads: an HSV
 * table (type 0, version 1 or 2), 72 x 8 x 8, value sRGB-encoded.
 */
export function checkTable(data, where) {
  const word = (i) => data.readUInt32LE(i);
  if (word(0) !== 0 || ![1, 2].includes(word(4))) throw new Error(`${where}'s table is not an HSV look table`);
  const dims = [word(8), word(12), word(16)];
  if (dims.join('x') !== TABLE_DIMS.join('x')) {
    throw new Error(
      `${where}'s table is ${dims.join(' x ')}, not ${TABLE_DIMS.join(' x ')}: generalise the look stage first`,
    );
  }
  const end = 20 + dims.reduce((a, b) => a * b, 1) * 12;
  if (word(end) !== 1) throw new Error(`${where}'s table does not look its value up sRGB-encoded`);
}

/**
 * A look's HSV table as three planes (hue shift, saturation scale, value
 * scale) of fixed-point integers, nodes in the file's order: value, then hue,
 * then saturation fastest.
 */
export function tablePlanes(look) {
  const where = `the ${look.name} look`;
  const data = expand(look.table);
  checkTable(data, where);
  const count = TABLE_DIMS.reduce((a, b) => a * b, 1);
  return [HUE_STEPS, SCALE_STEPS, SCALE_STEPS].map((steps, c) =>
    Int16Array.from({ length: count }, (_, n) => {
      const q = Math.round(data.readFloatLE(20 + n * 12 + c * 4) * steps);
      if (q < -32768 || q > 32767) throw new Error(`${where}'s table has a node out of fixed-point range`);
      return q;
    }),
  );
}

/**
 * What a node's neighbours predict it is, from the nodes before it in its
 * plane: the one at the previous saturation plus the one at the previous hue,
 * less the one at both (the engine's `rm_film_looks::predict`).
 */
export function predict(plane, n) {
  const [hues, sats] = TABLE_DIMS;
  const s = n % sats;
  const h = Math.floor(n / sats) % hues;
  if (s && h) return plane[n - 1] + plane[n - sats] - plane[n - sats - 1];
  if (s) return plane[n - 1];
  if (h) return plane[n - sats];
  return 0;
}

/**
 * The looks' tables, as the engine reads them: `MAGIC`, `VERSION`, the
 * number of looks, `HUE_STEPS` and `SCALE_STEPS` (u16), then every plane
 * of every look in order, each node its difference from `predict` (16 bits,
 * wrapping), all the high bytes first and then all the low bytes, which
 * leaves the installer's compressor runs of near-zero bytes.
 */
export function encodeTables(planes) {
  const residuals = planes.flat().flatMap((plane) => Array.from(plane, (q, n) => (q - predict(plane, n)) & 0xffff));
  const header = Buffer.alloc(10);
  header.write(MAGIC, 0, 'ascii');
  header.writeUInt8(VERSION, 4);
  header.writeUInt8(planes.length, 5);
  header.writeUInt16LE(HUE_STEPS, 6);
  header.writeUInt16LE(SCALE_STEPS, 8);
  const body = Buffer.alloc(residuals.length * 2);
  residuals.forEach((r, i) => {
    body[i] = r >> 8;
    body[residuals.length + i] = r & 0xff;
  });
  return Buffer.concat([header, body]);
}

/** A look's row: its name, camera and curves' points ("-" for none). Its table is in `TABLES`. */
export function lookRow(look) {
  const points = (key) => look.curves[key]?.join(' ') ?? '-';
  return ['look', look.name, look.camera, ...CURVES.map(points)].join('\t');
}

/**
 * The release whose exposure offsets edits saved before the baseline rule
 * keep (`Rule::takes_new_baselines`, mods/highlight_rule.rs), as the camera
 * table's do (scripts/rawmakase-cameras.mjs EDITS_BEFORE): a body's offset
 * sits on top of its camera-table offset, and the two moved together. The
 * script stops (`checkRule`) on a later release that moves anything, until a
 * new rule takes it and these two follow.
 */
export const EDITS_BEFORE = { tag: 'v0.11.0', sha: '9f6a5033c43243359618738599ff4a6ef5417d2b' };
export const RULE_RELEASE = 'v0.12.0';

/**
 * One "before" line for each body whose offset edits saved before the
 * baseline rule take from `older` (EDITS_BEFORE's film_looks.rs) instead:
 * the body and its offset then, 0 where it had none.
 */
export function beforeRows(exposure, older) {
  const then = new Map(older.map(({ model, ev }) => [model, String(Number(ev))]));
  const now = new Map(exposure.map(({ model, ev }) => [model, String(Number(ev))]));
  const models = [...new Set([...now.keys(), ...then.keys()])];
  return models
    .filter((model) => (then.get(model) ?? '0') !== (now.get(model) ?? '0'))
    .map((model) => ['before', model, then.get(model) ?? '0'].join('\t'));
}

/**
 * Stops a release that changes any look, offset or correction the committed
 * table holds, unless it is the release the baseline rule was made for: edits
 * made since the rule render with the committed table, and would move.
 */
export function checkRule(committed, made, tag) {
  if (tag === RULE_RELEASE) return;
  const rows = ({ tsv, tables }) => [
    ...tsv.split('\n').filter((l) => l !== '' && !l.startsWith('#') && !l.startsWith('before\t')),
    Buffer.from(tables).toString('base64'),
  ];
  const now = new Set(rows(made));
  const moved = rows(committed).filter((row) => !now.has(row));
  if (moved.length > 0) {
    throw new Error(
      `${tag ?? 'this commit'} changes ${moved.length} rows or tables that edits made since the baseline rule render with: ` +
        'add the next rule to mods/highlight_rule.rs first, then move RULE_RELEASE and EDITS_BEFORE here',
    );
  }
}

/** The "# Source:" line: which RAWmakase commit, its release, what it holds and what older edits keep. */
export function sourceLine({ sha, tag }, looks, offsets, corrections, before = []) {
  return (
    `# Source: RAWmakase ${LOOKS_DIR} and ${LIST_PATH} @ ${sha}${tag ? ` (${tag})` : ''}, ` +
    `${looks} looks, ${offsets} exposure offsets, ${corrections} colour corrections; ` +
    `edits saved before the baseline rule keep ${before.length} offsets of ${EDITS_BEFORE.tag} @ ${EDITS_BEFORE.sha}`
  );
}

/** The commit and release a table names, or null if it names none. */
export function recordedSource(tsv) {
  const m = /^# Source: RAWmakase .* @ ([0-9a-f]{40})(?: \((v[^)]+)\))?,/m.exec(tsv);
  return m ? { sha: m[1], tag: m[2] ?? null } : null;
}

/**
 * The table rewritten from the source's files, our comments kept and the
 * Source line and rows replaced, and the tables' binary file (`TABLES`).
 * `olderList` is EDITS_BEFORE's film_looks.rs, for the "before" lines.
 */
export function regenerate(tsv, { list, looks }, source, olderList) {
  const lines = tsv.split('\n');
  const end = lines.findIndex((l) => !l.startsWith('#'));
  const header = lines.slice(0, end === -1 ? lines.length : end);
  const at = header.findIndex((l) => l.startsWith('# Source:'));
  if (at === -1) throw new Error(`${TABLE} has no "# Source:" line in its header`);
  const { files, exposure, matrix } = parseList(list);
  const before = beforeRows(exposure, parseList(olderList).exposure);
  header[at] = sourceLine(source, files.length, exposure.length, matrix.length, before);
  const parsed = files.map(({ name, file }) => {
    if (!(file in looks)) throw new Error(`no ${file} was fetched`);
    return parseLook(looks[file], name);
  });
  const tables = encodeTables(parsed.map(tablePlanes));
  const rows = [
    ...parsed.map(lookRow),
    ...exposure.map(({ model, ev }) => ['exposure', model, ev].join('\t')),
    ...matrix.map(({ make, model, values }) => ['matrix', make, model, values.join(' ')].join('\t')),
    ...before,
  ];
  return { tsv: `${[...header, ...rows].join('\n')}\n`, tables };
}

async function fetchText(sha, path) {
  const url = `https://raw.githubusercontent.com/pch/rawmakase/${sha}/${path.split('/').map(encodeURIComponent).join('/')}`;
  const response = await fetch(url, { signal: AbortSignal.timeout(20000) });
  if (!response.ok) throw new Error(`${url}: HTTP ${response.status}`);
  return response.text();
}

/** film_looks.rs alone, at one commit. */
export const fetchList = (sha) => fetchText(sha, LIST_PATH);

/** film_looks.rs and every look file it lists, at one commit. */
export async function fetchSource(sha) {
  const list = await fetchText(sha, LIST_PATH);
  const looks = {};
  for (const { file } of parseList(list).files) looks[file] = await fetchText(sha, `${LOOKS_DIR}/${file}`);
  return { list, looks };
}

/** For check:sources: a warning when RAWmakase has released past the looks, else null. */
export async function filmLooksWarning(root) {
  // A checkout without the table (the e2e test's throwaway forks) has nothing to check.
  if (!existsSync(join(root, TABLE))) return null;
  const recorded = recordedSource(readFileSync(join(root, TABLE), 'utf8'));
  if (!recorded) return `${TABLE} names no RAWmakase source - node scripts/rawmakase-film-looks.mjs <release>`;
  let tags;
  try {
    tags = await releases();
  } catch (error) {
    return `could not list RAWmakase's releases, so ${TABLE} is unchecked (${error.code ?? error.message})`;
  }
  const [newest, sha] = [...tags].at(-1) ?? [];
  if (!newest || sha === recorded.sha) return null;
  const at = recorded.tag ?? `commit ${recorded.sha.slice(0, 8)}, not a release`;
  return `RAWmakase ${newest} is out and the Fuji-ish film looks are at ${at} - node scripts/rawmakase-film-looks.mjs ${newest}`;
}

async function main(ref) {
  if (!ref) throw new Error('usage: node scripts/rawmakase-film-looks.mjs <release tag, or full commit>');
  const tags = await releases();
  let source;
  if (tags.has(ref)) source = { sha: tags.get(ref), tag: ref };
  else if (/^[0-9a-f]{40}$/.test(ref)) source = { sha: ref, tag: [...tags].find(([, s]) => s === ref)?.[0] ?? null };
  else throw new Error(`${ref} is not a RAWmakase release tag or a full 40-character commit`);

  const root = join(dirname(fileURLToPath(import.meta.url)), '..');
  const path = join(root, TABLE);
  const binary = join(root, TABLES);
  const before = {
    tsv: readFileSync(path, 'utf8'),
    tables: existsSync(binary) ? readFileSync(binary) : Buffer.alloc(0),
  };
  const after = regenerate(
    before.tsv,
    await fetchSource(source.sha),
    source,
    await fetchList(EDITS_BEFORE.sha),
  );
  checkRule(before, after, source.tag);
  writeFileSync(path, after.tsv);
  writeFileSync(binary, after.tables);
  console.log(`  ${TABLE} and ${TABLES}: ${source.tag ?? 'commit'} ${source.sha.slice(0, 8)}`);
  const same = before.tsv === after.tsv && before.tables.equals(after.tables);
  console.log(same ? '  unchanged' : '  changed - measure the looks on the sheet RAWs before merging');
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  main(process.argv[2]).catch((error) => {
    console.error(`  ${error.message}`);
    process.exitCode = 1;
  });
}
