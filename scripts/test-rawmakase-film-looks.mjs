// Tests for scripts/rawmakase-film-looks.mjs.
//
// The one that matters: the committed table is exactly what the script makes
// from the RAWmakase commit it names, byte for byte. A hand edit to a row, or a
// script change that would alter one, fails here. It reads the looks from
// GitHub; offline it is skipped, in CI it fails.
//
// Run:  npm run test:checks   (or node scripts/test-rawmakase-film-looks.mjs)

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

import {
  BASE,
  GROUP,
  TABLE,
  TABLE_DIMS,
  description,
  expand,
  fetchSource,
  fnv1a,
  lookRow,
  parseList,
  parseLook,
  recordedSource,
  regenerate,
  sourceLine,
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

/** An HSV look table of the looks' size whose nodes change nothing, value sRGB-encoded. */
function identityTable({ dims = TABLE_DIMS, srgb = 1 } = {}) {
  const count = dims.reduce((a, b) => a * b, 1);
  const data = Buffer.alloc(20 + count * 12 + 4);
  data.writeUInt32LE(0, 0);
  data.writeUInt32LE(1, 4);
  dims.forEach((d, i) => data.writeUInt32LE(d, 8 + 4 * i));
  for (let n = 0; n < count; n++) {
    data.writeFloatLE(0, 20 + n * 12);
    data.writeFloatLE(1, 24 + n * 12);
    data.writeFloatLE(1, 28 + n * 12);
  }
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

await test('a table expands back to its bytes, and its check is theirs', () => {
  const bytes = identityTable();
  assert.deepEqual(expand(compress(bytes)), bytes);
  assert.equal(fnv1a(Buffer.from('a')), 'e40c292c');
});

await test('a look row is its name, camera, curves, check and table', () => {
  const look = parseLook(lookFile(), 'Test-ish');
  const row = lookRow(look).split('\t');
  assert.deepEqual(row.slice(0, 7), ['look', 'Test-ish', 'X100F', '0.000,0.000 255.000,255.000', '-', '-', '-']);
  assert.equal(row[7], fnv1a(identityTable()));
  assert.equal(row[8], look.table);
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
    () => lookRow(parseLook(lookFile({ table: compress(identityTable({ dims: [90, 30, 1] })) }), 'Test-ish')),
    /not 72 x 8 x 8/,
  );
  assert.throws(
    () => lookRow(parseLook(lookFile({ table: compress(identityTable({ srgb: 0 })) }), 'Test-ish')),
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
  const lines = regenerate(tsv, { list: LIST, looks: { 'test-ish.xmp': lookFile() } }, { sha, tag: null }).split('\n');
  assert.equal(lines[0], '# ours');
  assert.equal(lines[1], sourceLine({ sha, tag: null }, 1, 1, 1));
  assert.equal(lines[2], '# also ours');
  assert.equal(lines[3].split('\t')[1], 'Test-ish');
  assert.equal(lines[4], 'exposure\tX-T5\t0.25');
  assert.equal(lines[5], 'matrix\tNikon\tZ f\t1.0951 -0.0908 -0.0011 0.144 0.8539 0.0088 0.0548 -0.021 0.9614');
  assert.equal(lines.length, 7);
});

await test(`${TABLE} is what the script makes from the RAWmakase commit it names`, async () => {
  const tsv = readFileSync(join(root, TABLE), 'utf8');
  const source = recordedSource(tsv);
  assert.ok(source, 'the table has no "# Source:" line');
  let fetched;
  try {
    fetched = await fetchSource(source.sha);
  } catch (error) {
    if (inCI) throw error;
    return `could not fetch the looks: ${error.cause?.code ?? error.message}`;
  }
  const made = regenerate(tsv, fetched, source);
  if (made !== tsv) {
    const [a, b] = [tsv.split('\n'), made.split('\n')];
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
