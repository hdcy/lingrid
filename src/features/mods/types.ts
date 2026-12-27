/** One folder inside `Mods/`, as the backend reports it. */
export interface InstalledMod {
  /** Folder name without the leading dot used for disabling. */
  folder: string;
  path: string;
  /** Whether SMAPI will load it. */
  enabled: boolean;
  disabledByParent: boolean;
  name: string;
  author: string;
  version: string;
  uniqueId: string | null;
  duplicateId: boolean;
  description: string | null;
  /** Nexus mod id parsed from the manifest's update keys. */
  nexusId: number | null;
  updateKeys: string[];
  /** Required dependencies that are not installed at all. */
  missingDependencies: string[];
  /** Required dependencies that are installed but disabled, so SMAPI will not load them. */
  disabledDependencies: string[];
  /** True for folders without a readable manifest. */
  manifestMissing: boolean;
}

export type ModUpdate =
  | { status: 'available'; version: string; url: string | null; recommended: boolean }
  | { status: 'noUpdate' | 'unknown' | 'failed' };

/** One archive can hold several mods. */
export interface InstalledModsReport {
  folders: string[];
}

const record = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null;
const optionalString = (value: unknown) => value === null || typeof value === 'string';
const isStringArray = (value: unknown): value is string[] =>
  Array.isArray(value) && value.every(item => typeof item === 'string');

function invalid(): never { throw { code: 'invalidResponse' }; }

export function decodeMod(value: unknown): InstalledMod {
  if (!record(value) || typeof value.folder !== 'string' || typeof value.path !== 'string'
      || typeof value.disabledByParent !== 'boolean' || typeof value.enabled !== 'boolean' || typeof value.name !== 'string'
      || typeof value.author !== 'string' || typeof value.version !== 'string'
      || typeof value.duplicateId !== 'boolean' || !optionalString(value.uniqueId) || !optionalString(value.description)
      || !(value.nexusId === null || typeof value.nexusId === 'number')
      || !isStringArray(value.updateKeys)
      || !isStringArray(value.missingDependencies)
      || !isStringArray(value.disabledDependencies)
      || typeof value.manifestMissing !== 'boolean') return invalid();
  return value as unknown as InstalledMod;
}

export function decodeMods(value: unknown): InstalledMod[] {
  if (!Array.isArray(value)) return invalid();
  return value.map(decodeMod);
}

/** Derive a Nexus name search from Author.ModName, never a path or a custom URL. */
export function dependencySearchTerm(id: string): string {
  if (!/^[\p{L}\p{N}_. -]{1,256}$/u.test(id)) return '';
  return id.slice(id.indexOf('.') + 1).replace(/[._-]+/g, ' ')
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2').trim();
}

// Restrict links supplied by the update service to public mod pages.
export function releasePage(url: unknown): string | null {
  if (typeof url !== 'string') return null;
  try {
    const page = new URL(url);
    if (page.protocol !== 'https:' || page.username || page.password || page.port) return null;
    const paths: Record<string, RegExp> = {
      'www.nexusmods.com': /^\/stardewvalley\/mods\/\d+\/?$/,
      'www.curseforge.com': /^\/stardewvalley\/mods\/[\w-]+\/?$/,
      'www.moddrop.com': /^\/stardew-valley\/mods\/[\w-]+\/?$/,
      'community.playstarbound.com': /^\/resources\/[\w.-]+\/?$/,
      'github.com': /^\/[\w.-]+\/[\w.-]+\/releases(?:\/tag\/[\w.-]+)?\/?$/,
    };
    return Object.prototype.hasOwnProperty.call(paths, page.hostname) && paths[page.hostname].test(page.pathname)
      ? page.origin + page.pathname : null;
  } catch { return null; }
}

export function decodeUpdates(value: unknown): ModUpdate[] {
  if (!Array.isArray(value)) return invalid();
  return value.map(row => {
    if (!record(row)) return invalid();
    const { status, version, url, recommended } = row;
    if (status === 'available' && typeof version === 'string' && version.trim()
        && optionalString(url) && typeof recommended === 'boolean') {
      return { status, version, url: releasePage(url), recommended };
    }
    if (status === 'noUpdate' || status === 'unknown' || status === 'failed') return { status };
    return invalid();
  });
}

export function decodeReport(value: unknown): InstalledModsReport {
  if (!record(value) || !Array.isArray(value.folders)
      || !value.folders.every((folder: unknown) => typeof folder === 'string')) return invalid();
  return value as unknown as InstalledModsReport;
}
