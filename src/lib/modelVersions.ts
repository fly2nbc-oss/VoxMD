/**
 * Keeps only the newest version of each model family in a provider's model
 * list. Providers list every generation and every dated snapshot side by side
 * (gpt-4o, gpt-4o-2024-08-06, gpt-4.1, gpt-5 …), and nobody wants to pick from
 * eighty ids; but no provider says which entries replace which, so the family
 * is read from the id itself.
 *
 * An id splits at `- _ .` into tokens. Words name the family (`claude`,
 * `opus`, `mini`), small numbers are the version (`4`, `1` in `claude-opus-4-1`,
 * `v2` `5` in `eleven_flash_v2_5`), sizes stay part of the family (`70b`), and
 * from the first number of four or more digits on, everything numeric is a
 * snapshot date. Within a family the highest version wins; at the same version
 * a stable model beats a preview and an undated alias beats its snapshots,
 * else the newest snapshot. A vendor prefix (`openai/`) and a tag (`:free`)
 * belong to the family, so they never replace each other.
 */

const PRERELEASE = new Set(["preview", "exp", "experimental", "beta", "alpha", "rc"]);

export interface ParsedModelId {
  family: string;
  version: number[];
  date: number[];
  alias: boolean;
  prerelease: boolean;
}

export function parseModelId(id: string): ParsedModelId {
  const lower = id.toLowerCase().trim();
  const slash = lower.lastIndexOf("/");
  const vendor = slash >= 0 ? lower.slice(0, slash + 1) : "";
  let rest = slash >= 0 ? lower.slice(slash + 1) : lower;
  let tag = "";
  const colon = rest.indexOf(":");
  if (colon >= 0) {
    tag = rest.slice(colon);
    rest = rest.slice(0, colon);
  }
  const family: string[] = [];
  const version: number[] = [];
  const date: number[] = [];
  let alias = false;
  let prerelease = false;
  let inDate = false;
  for (const tok of rest.split(/[-_.]+/).filter(Boolean)) {
    let m: RegExpMatchArray | null;
    if (tok === "latest") {
      alias = true;
    } else if (PRERELEASE.has(tok)) {
      prerelease = true;
      // Numbers after "preview" are its date (gemini-2.5-pro-preview-05-06).
      inDate = true;
    } else if (/^\d+$/.test(tok)) {
      if (inDate || tok.length >= 4) {
        inDate = true;
        date.push(Number(tok));
      } else {
        version.push(Number(tok));
      }
    } else if ((m = tok.match(/^(\d+)o$/))) {
      // gpt-4o: the "o" is part of the generation, not a separate line.
      version.push(Number(m[1]));
    } else if ((m = tok.match(/^v(\d+)$/))) {
      version.push(Number(m[1]));
    } else if ((m = tok.match(/^([a-z]+)(\d+)$/))) {
      // o3, qwen3
      family.push(m[1]);
      version.push(Number(m[2]));
    } else {
      family.push(tok);
    }
  }
  return { family: vendor + family.join("-") + tag, version, date, alias, prerelease };
}

function compareNums(a: number[], b: number[]): number {
  for (let i = 0; i < Math.max(a.length, b.length); i++) {
    const d = (a[i] ?? 0) - (b[i] ?? 0);
    if (d !== 0) return d;
  }
  return 0;
}

/** Positive when `a` is the newer (preferred) entry of the same family. */
function compareParsed(a: ParsedModelId, b: ParsedModelId): number {
  return (
    compareNums(a.version, b.version) ||
    Number(!a.prerelease) - Number(!b.prerelease) ||
    Number(a.alias || a.date.length === 0) - Number(b.alias || b.date.length === 0) ||
    compareNums(a.date, b.date)
  );
}

/** The newest id of every family, in the order of `ids`. */
export function newestModels(ids: readonly string[]): string[] {
  const best = new Map<string, { id: string; parsed: ParsedModelId }>();
  for (const id of ids) {
    const parsed = parseModelId(id);
    const cur = best.get(parsed.family);
    if (!cur || compareParsed(parsed, cur.parsed) > 0) best.set(parsed.family, { id, parsed });
  }
  const keep = new Set([...best.values()].map((b) => b.id));
  return ids.filter((id) => keep.has(id));
}
