// Tests for scripts/rawmakase-film-looks.mjs.
//
// The one that matters: the committed table and its tables' binary file are
// exactly what the script makes from the RAWmakase commit it names, byte for
// byte. A hand edit to a row, or a
// script change that would alter one, fails here. It reads the looks from
// GitHub; offline it is skipped, in CI it fails.
//
// Run:  npm run test:checks   (or node scripts/test-rawmakase-film-looks.mjs)

import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

import {
  BASE,
  EDITS_BEFORE,
  GROUP,
  HUE_STEPS,
  MAGIC,
  SCALE_STEPS,
  TABLE,
  TABLES,
  TABLE_DIMS,
  VERSION,
  beforeRows,
  checkRule,
  description,
  encodeTables,
  expand,
  fetchList,
  fetchSource,
  lookRow,
  parseList,
  parseLook,
  predict,
  recordedSource,
  regenerate,
  sourceLine,
  tablePlanes,
} from './rawmakase-film-looks.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const inCI = process.env.CI === 'true' || process.env.CI === '1';

let ran = 0;
let failed = 0;
const test = async (name, fn) => {
  ran += 1;
  try {
    const skipped = await fn();
    console.log(`  ${skipped ? `skip  ${name} (${skipped})` : `ok    ${name}`}`);
  } catch (error) {
    failed += 1;
    console.log(`  FAIL  ${name}`);
    for (const line of String(error.message ?? error).split('\n')) console.log(`          ${line}`);
  }
};

const ALPHABET = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ.-:+=^!/*?`'|()[]{}@%$#";

/** `bytes` in Adobe's encoding (RAWmakase enhanced.rs `compress`). */
function compress(bytes) {
  const length = Buffer.alloc(4);
  length.writeUInt32LE(bytes.length);
  const all = Buffer.concat([length, deflateSync(bytes)]);
  let text = '';
  for (let at = 0; at < all.length; at += 4) {
    const chunk = all.subarray(at, at + 4);
    let value = 0;
    for (let k = 0; k < chunk.length; k++) value += chunk[k] * 256 ** k;
    for (let k = 0; k < chunk.length + 1; k++) {
      text += ALPHABET[value % 85];
      value = Math.floor(value / 85);
    }
  }
  return text;
}

/**
 * An HSV look table of the looks' size, value sRGB-encoded, whose nodes change
 * nothing, or are `node(n)`.
 */
function identityTable({ dims = TABLE_DIMS, srgb = 1, node = () => [0, 1, 1] } = {}) {
  const count = dims.reduce((a, b) => a * b, 1);
  const data = Buffer.alloc(20 + count * 12 + 4);
  data.writeUInt32LE(0, 0);
  data.writeUInt32LE(1, 4);
  dims.forEach((d, i) => data.writeUInt32LE(d, 8 + 4 * i));
  for (let n = 0; n < count; n++) node(n).forEach((v, c) => data.writeFloatLE(v, 20 + n * 12 + c * 4));
  data.writeUInt32LE(srgb, 20 + count * 12);
  return data;
}

const lookFile = ({
  name = 'Test-ish',
  camera = 'X100F',
  table = compress(identityTable()),
  extra = '',
  curves = '',
} = {}) =>
  `<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
  <rdf:Description rdf:about="" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/"
   crs:PresetType="Look" crs:UUID="0123" crs:CameraProfile="${BASE}" ${extra}
   crs:LookTable="0123456789ABCDEF0123456789ABCDEF" crs:Table_0123456789ABCDEF0123456789ABCDEF="${table}">
   <crs:Name><rdf:Alt><rdf:li xml:lang="x-default">${name}</rdf:li></rdf:Alt></crs:Name>
   <crs:Group><rdf:Alt><rdf:li xml:lang="x-default">${GROUP}</rdf:li></rdf:Alt></crs:Group>
   <crs:Description><rdf:Alt><rdf:li xml:lang="x-default">${description(camera).replaceAll("'", '&apos;')}</rdf:li></rdf:Alt></crs:Description>
   <crs:ToneCurvePV2012><rdf:Seq><rdf:li>0.000, 0.000</rdf:li><rdf:li>255.000, 255.000</rdf:li></rdf:Seq></crs:ToneCurvePV2012>
   ${curves}
  </rdf:Description></rdf:RDF></x:xmpmeta>`;

const LIST = `const FILES: &[(&str, &str)] = files![
    "Test-ish" => "test-ish.xmp",
];
const EXPOSURE: &[(&str, f32)] = &[
    ("X-T5", 0.25),
];
const MATRIX: &[(&str, &str, [[f32; 3]; 3])] = &[(
    "Nikon",
    "Z f",
    [
        [1.0951, -0.0908, -0.0011],
        [0.144, 0.8539, 0.0088],
        [0.0548, -0.021, 0.9614],
    ],
)];`;

await test('the list gives each look its file, each body its offset and correction', () => {
  assert.deepEqual(parseList(LIST), {
    files: [{ name: 'Test-ish', file: 'test-ish.xmp' }],
    exposure: [{ model: 'X-T5', ev: '0.25' }],
    matrix: [
      {
        make: 'Nikon',
        model: 'Z f',
        values: ['1.0951', '-0.0908', '-0.0011', '0.144', '0.8539', '0.0088', '0.0548', '-0.021', '0.9614'],
      },
    ],
  });
  assert.throws(() => parseList(LIST.replace(/\(\s*"Nikon"[\s\S]*\)\]/, ']')), /no colour corrections/);
  assert.throws(() => parseList('const FILES: &[(&str, &str)] = files![];'), /EXPOSURE/);
});

await test('a table expands back to its bytes', () => {
  const bytes = identityTable();
  assert.deepEqual(expand(compress(bytes)), bytes);
});

/** The nodes `encodeTables` wrote, as the engine reads them (rm_film_looks.rs `decode_tables`). */
function decodeTables(bin) {
  assert.equal(bin.toString('ascii', 0, 4), MAGIC);
  assert.equal(bin[4], VERSION);
  const looks = bin[5];
  const steps = [bin.readUInt16LE(6), bin.readUInt16LE(8), bin.readUInt16LE(8)];
  const count = TABLE_DIMS.reduce((a, b) => a * b, 1);
  const total = looks * 3 * count;
  assert.equal(bin.length, 10 + total * 2);
  const residual = (i) => (((bin[10 + i] << 8) | bin[10 + total + i]) << 16) >> 16;
  return Array.from({ length: looks }, (_, l) =>
    [0, 1, 2].map((c) => {
      const plane = new Int16Array(count);
      const at = (l * 3 + c) * count;
      for (let n = 0; n < count; n++) plane[n] = residual(at + n) + predict(plane, n);
      return Array.from(plane, (q) => q / steps[c]);
    }),
  );
}

await test('the tables round to their fixed-point steps and read back', () => {
  // Nodes that move on every axis, and one past the 16-bit residual's range.
  const node = (n) => [((n * 7919) % 6001) / 100 - 30, 0.5 + ((n * 104729) % 1501) / 1000, 2 - (n % 577) / 400];
  const look = parseLook(lookFile({ table: compress(identityTable({ node })) }), 'Test-ish');
  const planes = tablePlanes(look);
  const bin = encodeTables([planes, tablePlanes(parseLook(lookFile(), 'Test-ish'))]);
  const [read, identity] = decodeTables(bin);
  const count = TABLE_DIMS.reduce((a, b) => a * b, 1);
  for (let n = 0; n < count; n++) {
    const want = node(n).map(Math.fround);
    assert.ok(Math.abs(read[0][n] - want[0]) <= 0.5 / HUE_STEPS, `hue ${n}`);
    for (const c of [1, 2]) assert.ok(Math.abs(read[c][n] - want[c]) <= 0.5 / SCALE_STEPS, `scale ${c} ${n}`);
    assert.deepEqual([identity[0][n], identity[1][n], identity[2][n]], [0, 1, 1]);
  }
  assert.throws(
    () => tablePlanes(parseLook(lookFile({ table: compress(identityTable({ node: () => [0, 9, 1] })) }), 'Test-ish')),
    /fixed-point range/,
  );
});

await test('a look row is its name, camera and curves', () => {
  const look = parseLook(lookFile(), 'Test-ish');
  const row = lookRow(look).split('\t');
  assert.deepEqual(row, ['look', 'Test-ish', 'X100F', '0.000,0.000 255.000,255.000', '-', '-', '-']);
  assert.equal(lookRow(parseLook(lookFile({ camera: 'X100VI' }), 'Test-ish')).split('\t')[2], 'X100VI');
  const red =
    '<crs:ToneCurvePV2012Red><rdf:Seq><rdf:li>0, 10</rdf:li><rdf:li>255, 255</rdf:li></rdf:Seq></crs:ToneCurvePV2012Red>';
  assert.equal(lookRow(parseLook(lookFile({ curves: red }), 'Test-ish')).split('\t')[4], '0,10 255,255');
});

await test('anything the table has no column for stops the script', () => {
  assert.throws(() => parseLook(lookFile({ extra: 'crs:Exposure2012="0.5"' }), 'Test-ish'), /Exposure2012/);
  assert.throws(() => parseLook(lookFile(), 'Other-ish'), /calls it/);
  assert.throws(() => parseLook(lookFile().replace(BASE, 'Adobe Standard'), 'Test-ish'), /CameraProfile/);
  assert.throws(() => parseLook(lookFile().replace('Measured', 'Fitted'), 'Test-ish'), /description changed/);
  assert.throws(() => parseLook(lookFile({ camera: 'X-T5' }), 'Test-ish'), /description changed/);
  assert.throws(
    () => tablePlanes(parseLook(lookFile({ table: compress(identityTable({ dims: [90, 30, 1] })) }), 'Test-ish')),
    /not 72 x 8 x 8/,
  );
  assert.throws(
    () => tablePlanes(parseLook(lookFile({ table: compress(identityTable({ srgb: 0 })) }), 'Test-ish')),
    /sRGB-encoded/,
  );
});

await test('the Source line names the commit and release, and is read back', () => {
  const sha = 'a'.repeat(40);
  assert.deepEqual(recordedSource(sourceLine({ sha, tag: 'v1.2.3' }, 20, 16, 1)), { sha, tag: 'v1.2.3' });
  assert.deepEqual(recordedSource(sourceLine({ sha, tag: null }, 20, 16, 1)), { sha, tag: null });
});

await test('regenerating keeps our comments and replaces the Source line and rows', () => {
  const sha = 'b'.repeat(40);
  const tsv = '# ours\n# Source: old\n# also ours\nlook\told\n';
  const made = regenerate(tsv, { list: LIST, looks: { 'test-ish.xmp': lookFile() } }, { sha, tag: null }, LIST);
  const lines = made.tsv.split('\n');
  assert.equal(lines[0], '# ours');
  assert.equal(lines[1], sourceLine({ sha, tag: null }, 1, 1, 1));
  assert.equal(lines[2], '# also ours');
  assert.equal(lines[3].split('\t')[1], 'Test-ish');
  assert.equal(lines[4], 'exposure\tX-T5\t0.25');
  assert.equal(lines[5], 'matrix\tNikon\tZ f\t1.0951 -0.0908 -0.0011 0.144 0.8539 0.0088 0.0548 -0.021 0.9614');
  assert.equal(lines.length, 7);
  assert.deepEqual(made.tables, encodeTables([tablePlanes(parseLook(lookFile(), 'Test-ish'))]));
});

await test('a body whose offset moved keeps its older one on a "before" line, 0 for none', () => {
  const now = [
    { model: 'X-T5', ev: '0.25' },
    { model: 'X100VI', ev: '0.2' },
    { model: 'X-H2', ev: '0.1' },
  ];
  const then = [
    { model: 'X-T5', ev: '0.25' },
    { model: 'X100VI', ev: '0.25' },
    { model: 'X-T1', ev: '0.15' },
  ];
  assert.deepEqual(beforeRows(now, then), ['before\tX100VI\t0.25', 'before\tX-H2\t0', 'before\tX-T1\t0.15']);
  assert.deepEqual(beforeRows(now, now), []);
});

await test('a later release that changes a row or a table stops the script', () => {
  const table = (ev, tables = [1, 2]) => ({
    tsv: ['# Source: x', `exposure\tX-T5\t${ev}`, 'before\tX-T5\t0.1', ''].join('\n'),
    tables: Buffer.from(tables),
  });
  assert.doesNotThrow(() => checkRule(table('0.25'), table('0.3'), 'v0.12.0'));
  assert.doesNotThrow(() => checkRule(table('0.25'), table('0.25'), 'v99.0.0'));
  assert.throws(() => checkRule(table('0.25'), table('0.3'), 'v99.0.0'), /add the next rule/);
  assert.throws(() => checkRule(table('0.25'), table('0.25', [1, 3]), 'v99.0.0'), /add the next rule/);
});

await test(`${TABLE} and ${TABLES} are what the script makes from the RAWmakase commits it names`, async () => {
  const tsv = readFileSync(join(root, TABLE), 'utf8');
  assert.ok(existsSync(join(root, TABLES)), `${TABLES} is missing`);
  const tables = readFileSync(join(root, TABLES));
  const source = recordedSource(tsv);
  assert.ok(source, 'the table has no "# Source:" line');
  let fetched;
  let older;
  try {
    fetched = await fetchSource(source.sha);
    older = await fetchList(EDITS_BEFORE.sha);
  } catch (error) {
    if (inCI) throw error;
    return `could not fetch the looks: ${error.cause?.code ?? error.message}`;
  }
  const made = regenerate(tsv, fetched, source, older);
  assert.ok(made.tables.equals(tables), `${TABLES} differs - regenerate it, never edit it`);
  if (made.tsv !== tsv) {
    const [a, b] = [tsv.split('\n'), made.tsv.split('\n')];
    let i = 0;
    while (a[i] === b[i]) i += 1;
    assert.fail(
      `line ${i + 1} differs - regenerate it, never edit it:\n  table:  ${a[i]?.slice(0, 80)}\n  script: ${b[i]?.slice(0, 80)}`,
    );
  }
});

console.log('');
console.log(`  ${ran - failed}/${ran} passed`);
process.exitCode = failed > 0 ? 1 : 0;
