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
  /** Required dependencies that are not installed at all. */
  missingDependencies: string[];
  /** Required dependencies that are installed but disabled, so SMAPI will not load them. */
  disabledDependencies: string[];
  /** True for folders without a readable manifest. */
  manifestMissing: boolean;
}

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
      || !isStringArray(value.missingDependencies)
      || !isStringArray(value.disabledDependencies)
      || typeof value.manifestMissing !== 'boolean') return invalid();
  return value as unknown as InstalledMod;
}

export function decodeMods(value: unknown): InstalledMod[] {
  if (!Array.isArray(value)) return invalid();
  return value.map(decodeMod);
}

export function decodeReport(value: unknown): InstalledModsReport {
  if (!record(value) || !Array.isArray(value.folders)
      || !value.folders.every((folder: unknown) => typeof folder === 'string')) return invalid();
  return value as unknown as InstalledModsReport;
}
