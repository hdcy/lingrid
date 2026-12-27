import { call } from '../../shared/ipc.ts';
import { decodeMods, decodeReport, decodeUpdates, releasePage, type InstalledMod } from './types.ts';

export const modsApi = {
  list: (path: string) => call('list_mods', { path }, decodeMods),
  checkUpdates: (rows: InstalledMod[], apiVersion: string | null) => call('check_mod_updates', {
    mods: rows.map(({ uniqueId, version, updateKeys }) => ({ id: uniqueId, installedVersion: version, updateKeys })),
    apiVersion,
  }, decodeUpdates),
  dependencyPage: (id: string) => call('mod_dependency_page', { id }, releasePage),
  setEnabled: (path: string, mod: InstalledMod, enabled: boolean) =>
    call('set_mod_enabled', { path, modPath: mod.path, uniqueId: mod.uniqueId, enabled }, () => undefined),
  remove: (path: string, mod: InstalledMod) => call('remove_mod', { path, modPath: mod.path, uniqueId: mod.uniqueId }, () => undefined),
  /** Opens the archive picker; resolves to null when the user cancels. */
  pickArchive: () => call('pick_mod_archive', undefined, value => value === null ? null : String(value)),
  install: (path: string, archive: string) => call('install_mod', { path, archive }, decodeReport),
};
