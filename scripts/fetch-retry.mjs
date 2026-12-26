// The one fetch the scripts read their sources with. A network error, HTTP 429
// or a 5xx is tried again, so a host's bad minute does not fail a check; every
// other status fails at once. What the body says is the caller's to judge, and
// is never fetched again for being wrong.
//
// Test: node scripts/test-fetch-retry.mjs

/** Waits before the second, third and fourth attempts. */
const WAITS_MS = [1000, 3000, 9000];

/** The longest a Retry-After is honoured. */
const LONGEST_WAIT_MS = 60_000;

const READ = {
  text: (response) => response.text(),
  json: (response) => response.json(),
  bytes: async (response) => new Uint8Array(await response.arrayBuffer()),
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** Retry-After (seconds, or an HTTP date) in ms, or null when there is none to read. */
function retryAfter(header) {
  if (!header) return null;
  const ms = /^\d+$/.test(header) ? Number(header) * 1000 : Date.parse(header) - Date.now();
  return Number.isNaN(ms) ? null : Math.min(Math.max(ms, 0), LONGEST_WAIT_MS);
}

/**
 * The body at `url`, read `as` 'text', 'json' or 'bytes'. Throws "url: HTTP status",
 * or "url: code" with the network error's cause, once there is nothing left to try.
 * `timeoutMs` is each attempt's own. `fetch` and `wait` are for the tests.
 */
export async function fetchRetry(
  url,
  { headers, timeoutMs = 20_000, as = 'text', fetch = globalThis.fetch, wait = sleep } = {},
) {
  for (let attempt = 0; ; attempt += 1) {
    const last = attempt === WAITS_MS.length;
    let response;
    try {
      response = await fetch(url, { headers, signal: AbortSignal.timeout(timeoutMs) });
      if (response.ok) return await READ[as](response);
      await response.body?.cancel();
    } catch (error) {
      if (last) throw new Error(`${url}: ${error.cause?.code ?? error.message}`, { cause: error.cause });
      await wait(WAITS_MS[attempt]);
      continue;
    }
    const transient = response.status === 429 || response.status >= 500;
    if (!transient || last) throw new Error(`${url}: HTTP ${response.status}`);
    await wait(retryAfter(response.headers.get('retry-after')) ?? WAITS_MS[attempt]);
  }
}
