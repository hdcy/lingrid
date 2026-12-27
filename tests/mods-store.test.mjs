import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { createPinia, setActivePinia } from 'pinia';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { setImmediate } from 'node:timers/promises';
import { useGameStore } from '../src/features/game/store.ts';
import { preferenceError } from '../src/shared/preferences.ts';
import { nexusApi } from '../src/features/nexus/api.ts';
import { useNexusStore } from '../src/features/nexus/store.ts';
import { modsApi } from '../src/features/mods/api.ts';
import { smapiApi } from '../src/features/smapi/api.ts';
import { useModsStore } from '../src/features/mods/store.ts';
import { decodeMod, decodeMods, decodeReport, decodeUpdates, dependencySearchTerm } from '../src/features/mods/types.ts';

const mod = overrides => ({
  folder: 'Alpha',
  path: '/game/Mods/Alpha',
  enabled: true,
  disabledByParent: false,
  duplicateId: false,
  name: 'Alpha',
  author: 'A',
  version: '1.0.0',
  uniqueId: 'A.Alpha',
  description: null,
  nexusId: 1234,
  updateKeys: ['Nexus:1234'],
  missingDependencies: [],
  disabledDependencies: [],
  manifestMissing: false,
  ...overrides,
});

let calls;
beforeEach(() => {
  calls = [];
  const preferences = new Map();
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: key => preferences.get(key) ?? null,
    setItem: (key, value) => preferences.set(key, value),
  } });
  preferenceError.value = false;
  setActivePinia(createPinia());
  modsApi.list = async () => { calls.push('list'); return [mod()]; };
  modsApi.setEnabled = async (path, mod, enabled) => { calls.push(`enabled:${mod.path}:${enabled}`); };
  modsApi.remove = async (path, mod) => { calls.push(`remove:${mod.path}`); };
  modsApi.pickArchive = async () => '/tmp/SomeMod.zip';
  modsApi.install = async (path, archive) => { calls.push(`install:${archive}`); return { folders: ['SomeMod'] }; };
});

test('the list follows the selected game and is not fetched twice', async () => {
  const store = useModsStore();

  await store.refresh('/game');
  assert.equal(store.mods.length, 1);
  assert.equal(store.enabled.length, 1);
  assert.equal(store.disabled.length, 0);

  await store.refresh('/game');
  assert.equal(calls.filter(call => call === 'list').length, 1, 'unchanged selection is not refetched');

  store.refresh('/other', true);
  assert.equal(store.mods.length, 0, 'a new selection clears the list first');
});

test('same-game scans keep visible rows and reuse only unchanged copies', async () => {
  const store = useModsStore();
  const list = (deps = []) => [
    mod({ path: '/game/Mods/Group/Alpha' }),
    mod({ path: '/game/Mods/Other/Alpha', disabledDependencies: deps }),
    mod({ path: '/game/Mods/Group/.Alpha', enabled: false }),
  ];
  modsApi.list = async () => list();
  await store.refresh('/game');
  const [first, other, disabled] = store.mods;
  const pending = Promise.withResolvers();
  modsApi.list = () => pending.promise;
  const loading = store.refresh('/game', true);
  assert.equal(store.mods[0], first);
  assert.equal(store.mods.length, 3);
  assert.equal(new Set(store.mods.map(row => row.rowId)).size, 3);
  pending.resolve(list(['Example.Mod']).reverse());
  await loading;
  assert.equal(store.mods[0], disabled);
  assert.equal(store.mods[2], first);
  assert.notEqual(store.mods[1], other);
  assert.equal(store.mods[1].rowId, other.rowId);
  assert.deepEqual(store.mods[1].disabledDependencies, ['Example.Mod']);
  modsApi.list = async () => { throw { code: 'modsUnreadable' }; };
  await store.refresh('/game', true);
  assert.deepEqual(store.mods, []);
  assert.equal(store.error.code, 'modsUnreadable');
});

test('a successful rename follows only the toggled copy on Windows and Linux', async () => {
  for (const base of ['/game/Mods/', 'C:\\game\\Mods\\']) {
    const store = useModsStore();
    let enabled = true;
    modsApi.list = async () => [mod({ path: base + (enabled ? 'Alpha' : '.Alpha'), enabled })];
    modsApi.setEnabled = async (_game, _row, value) => { enabled = value; };
    await store.refresh(base);
    const first = store.mods[0];
    await store.setEnabled(base, first, false);
    assert.equal(store.mods[0].rowId, first.rowId);
    assert.equal(store.mods[0].enabled, false);
    store.askRemove(base, first);
    assert.equal(store.confirmingRemove, null);
    await store.setEnabled(base, store.mods[0], true);
    assert.equal(store.mods[0].rowId, first.rowId);
  }
});

test('toggling a mod uses the dot convention and reloads', async () => {
  const store = useModsStore();
  await store.refresh('/game');

  await store.setEnabled('/game', store.mods[0], false);

  assert.deepEqual(calls, ['list', 'enabled:/game/Mods/Alpha:false', 'list']);
  assert.equal(store.notice, 'mods.disabledNotice');
  assert.equal(store.busy, false);
});

test('deleting needs an explicit confirmation first', async () => {
  const store = useModsStore();
  await store.refresh('/game');

  store.askRemove('/game', store.mods[0]);
  assert.equal(store.confirmingRemove.mod, store.mods[0]);
  store.cancelRemove();
  assert.equal(store.confirmingRemove, null);
  assert.ok(!calls.includes('remove:/game/Mods/Alpha'), 'cancelling does nothing');

  store.askRemove('/game', store.mods[0]);
  await store.remove('/game', store.mods[0]);

  assert.deepEqual(calls, ['list', 'remove:/game/Mods/Alpha', 'list']);
  assert.equal(store.confirmingRemove, null);
  assert.equal(store.notice, 'mods.removedNotice');
});

test('installing asks for an archive and skips when the picker is cancelled', async () => {
  const store = useModsStore();
  await store.refresh('/game');

  await store.install('/game');
  assert.ok(calls.includes('install:/tmp/SomeMod.zip'));
  assert.equal(store.notice, 'mods.installedNotice');

  calls = [];
  modsApi.pickArchive = async () => null;
  await store.install('/game');
  assert.deepEqual(calls, [], 'cancelling the picker installs nothing');
  assert.equal(store.notice, null);
});

test('the ZIP receipt uses the actual folders and expires with the game', async () => {
  const store = useModsStore();
  const pending = Promise.withResolvers();
  modsApi.install = () => pending.promise;
  await store.refresh('/game');
  const job = store.install('/game');
  await setImmediate();
  assert.equal(store.installing, true);
  assert.deepEqual(store.installedFolders, []);
  pending.resolve({ folders: ['Alpha', 'Beta'] });
  await job;
  assert.equal(store.installing, false);
  assert.deepEqual(store.installedFolders, ['Alpha', 'Beta']);
  await store.refresh('/other');
  assert.deepEqual(store.installedFolders, []);
});

test('failures are surfaced with their error code', async () => {
  modsApi.setEnabled = async () => { throw { code: 'modRenameFailed', detail: 'fixture' }; };
  const store = useModsStore();
  await store.refresh('/game');

  await store.setEnabled('/game', store.mods[0], false);

  assert.equal(store.error.code, 'modRenameFailed');
  assert.equal(store.busy, false);
});

test('mod payloads are validated at the IPC boundary', () => {
  assert.deepEqual(decodeMod(mod()), mod());
  assert.deepEqual(decodeMods([mod()]), [mod()]);
  assert.throws(() => decodeMod(mod({ enabled: 'yes' })));
  assert.throws(() => decodeMod(mod({ nexusId: '1234' })));
  assert.throws(() => decodeMod(mod({ updateKeys: [1234] })));
  assert.throws(() => decodeMod(mod({ uniqueId: undefined })));
  assert.throws(() => decodeMod(mod({ duplicateId: 1 })));
  assert.throws(() => decodeMod(mod({ disabledByParent: null })));
  assert.throws(() => decodeMods({ mods: [] }));

  assert.deepEqual(decodeReport({ folders: ['A'] }), { folders: ['A'] });
  assert.throws(() => decodeReport({ folders: [1] }));
  assert.throws(() => decodeReport({}));
});

test('only the confirmed copy in the selected game can be deleted', async () => {
  const store = useModsStore();
  modsApi.list = async () => [mod(), mod({ enabled: false, path: '/game/Mods/.Alpha' })];
  await store.refresh('/game');
  const [active, disabled] = store.mods;
  store.askRemove('/game', disabled);
  await store.remove('/game', active);
  await store.remove('/other', disabled);
  assert.deepEqual(calls, []);
  await store.remove('/game', disabled);
  assert.deepEqual(calls, ['remove:/game/Mods/.Alpha']);
  store.askRemove('/game', store.mods[0]);
  await store.refresh('/other');
  assert.equal(store.confirmingRemove, null);
});

test('a late scan of A cannot replace the mod list for B', async () => {
  const store = useModsStore();
  const old = Promise.withResolvers();
  modsApi.list = async path => path === '/A' ? old.promise : [mod({ path: '/B/Mods/Shared' })];
  const first = store.refresh('/A');
  await store.refresh('/B');
  old.resolve([mod({ path: '/A/Mods/Shared' })]);
  await first;
  assert.equal(store.mods[0]?.path, '/B/Mods/Shared');
});

test('an outdated failure does not release the current busy state', async () => {
  const store = useModsStore();
  const first = Promise.withResolvers();
  const second = Promise.withResolvers();
  modsApi.list = path => path === '/A' ? first.promise : second.promise;
  const a = store.refresh('/A');
  const b = store.refresh('/B');
  first.reject({ code: 'lateError' });
  await a;
  assert.equal(store.error, null);
  assert.equal(store.busy, true);
  await store.refresh(null);
  second.resolve([mod()]);
  await b;
  assert.deepEqual(store.mods, []);
  assert.equal(store.busy, false);
});

test('changing games and returning during the picker invalidates the old install', async () => {
  const store = useModsStore();
  const picker = Promise.withResolvers();
  modsApi.pickArchive = () => picker.promise;
  await store.refresh('/game');
  const install = store.install('/game');
  await store.refresh('/other');
  await store.refresh('/game');
  picker.resolve('/tmp/wrong.zip');
  await install;
  assert.deepEqual(calls, ['list', 'list', 'list']);
  assert.equal(store.notice, null);
});

const available = {
  status: 'available', version: '1.10.0', recommended: true, url: 'https://www.nexusmods.com/stardewvalley/mods/1234',
};

test('startup checks the first selected game once and a saved opt-out still allows manual checks', async t => {
  const status = t.mock.method(smapiApi, 'status', async () => ({ version: '4.2.0' }));
  const check = t.mock.method(modsApi, 'checkUpdates', async () => [available]);
  const first = useModsStore();
  await first.selectGame(null);
  assert.equal(check.mock.callCount(), 0);
  await first.selectGame('/A');
  assert.equal(first.updatable.length, 1);
  assert.equal(check.mock.calls[0].arguments[1], '4.2.0');
  await first.selectGame('/B');
  await first.selectGame('/A');
  assert.equal(first.updateSummary, null);
  assert.equal(check.mock.callCount(), 1);
  first.autoCheck = false;

  setActivePinia(createPinia());
  const second = useModsStore();
  assert.equal(second.autoCheck, false);
  await second.selectGame('/A');
  assert.equal(status.mock.callCount(), 1);
  await second.checkUpdates('/A');
  assert.equal(check.mock.callCount(), 2);
  assert.deepEqual(second.updateSummary, { available: 1, noUpdate: 0, unknown: 0, failed: 0 });
  second.autoCheck = true;
  setActivePinia(createPinia());
  await useModsStore().selectGame('/A');
  assert.equal(check.mock.callCount(), 3);
});

test('unreadable preferences or disabling the switch before a check prevent automatic requests', async t => {
  const check = t.mock.method(modsApi, 'checkUpdates', async () => [available]);
  const status = t.mock.method(smapiApi, 'status', async () => ({ version: null }));
  const store = useModsStore();
  const loading = store.selectGame('/A');
  store.autoCheck = false;
  await loading;
  localStorage.getItem = () => { throw new Error('unavailable'); };
  setActivePinia(createPinia());
  const reopened = useModsStore();
  await reopened.selectGame('/A');
  assert.equal(reopened.autoCheck, false);
  assert.equal(status.mock.callCount(), 0);
  assert.equal(check.mock.callCount(), 0);
});

test('a manual check reads the current manifest and coalesces identical backups', async t => {
  const store = useModsStore();
  await store.refresh('/game');
  modsApi.list = async () => [mod({ version: '2.0' }), mod({ version: '2.0', path: '/game/Mods/.Alpha', enabled: false })];
  t.mock.method(smapiApi, 'status', async () => ({ version: null }));
  const check = t.mock.method(modsApi, 'checkUpdates', async () => [{ status: 'noUpdate' }]);
  await store.checkUpdates('/game');
  assert.equal(check.mock.callCount(), 1);
  assert.deepEqual(check.mock.calls[0].arguments[0].map(row => row.version), ['2.0']);
  assert.equal(store.updateSummary.noUpdate, 2);
});

test('separate copies are checked independently and incomplete manifests stay unknown', async t => {
  const store = useModsStore();
  modsApi.list = async () => [mod(), mod({ enabled: false, uniqueId: 'a.alpha', version: '2.0.0', path: '/game/Mods/.Alpha' }),
    mod({ uniqueId: null, manifestMissing: true }), mod({ version: '' })];
  const status = t.mock.method(smapiApi, 'status', async () => ({ version: null }));
  const check = t.mock.method(modsApi, 'checkUpdates', async (batch, api) => {
    assert.equal(batch.length, 1);
    assert.equal(api, null);
    return [batch[0].enabled ? available : { status: 'noUpdate' }];
  });
  await store.refresh('/game');
  await store.checkUpdates('/game');
  assert.equal(status.mock.callCount(), 1);
  assert.equal(check.mock.callCount(), 2);
  assert.deepEqual(store.updateSummary, { available: 1, noUpdate: 1, unknown: 2, failed: 0 });
  assert.equal(store.updatable[0].path, '/game/Mods/Alpha');
  await store.changed('/game');
  assert.equal(store.updateSummary, null);
});

test('a failed batch preserves completed results and a manual retry clears the error', async t => {
  const store = useModsStore();
  modsApi.list = async () => Array.from({ length: 101 }, (_, i) => mod({ uniqueId: 'A.' + i, path: '/game/Mods/' + i }));
  t.mock.method(smapiApi, 'status', async () => ({ version: null }));
  let offline = true;
  const check = t.mock.method(modsApi, 'checkUpdates', async batch => {
    if (batch.length === 1 && offline) throw { code: 'modUpdatesUnavailable' };
    return batch.map(() => available);
  });
  await store.refresh('/game');
  await store.checkUpdates('/game');
  assert.equal(check.mock.callCount(), 2);
  assert.equal(store.updateError.code, 'modUpdatesUnavailable');
  assert.equal(store.error, null);
  assert.deepEqual(store.updateSummary, { available: 100, noUpdate: 0, unknown: 0, failed: 1 });
  offline = false;
  await store.checkUpdates('/game');
  assert.equal(store.updateError, null);
  assert.equal(store.updatable.length, 101);
});

test('an old check cannot update a new scan, unlock its button or submit later batches', async t => {
  const store = useModsStore();
  const old = Promise.withResolvers();
  const fresh = Promise.withResolvers();
  modsApi.list = async () => [mod(), mod({ enabled: false, version: '2.0.0', path: '/game/Mods/.Alpha' })];
  t.mock.method(smapiApi, 'status', async () => ({ version: null }));
  const check = t.mock.method(modsApi, 'checkUpdates', () => old.promise);
  const pending = store.selectGame('/A');
  await setImmediate();
  await store.checkUpdates('/A');
  assert.equal(check.mock.callCount(), 1);
  await store.selectGame('/B');
  modsApi.list = async () => [mod()];
  await store.selectGame('/A');
  check.mock.mockImplementation(() => fresh.promise);
  const active = store.checkUpdates('/A');
  old.resolve([available]);
  await pending;
  assert.equal(store.checking, true);
  assert.equal(store.updateSummary, null);
  assert.equal(check.mock.callCount(), 2);
  fresh.resolve([{ status: 'noUpdate' }]);
  await active;
  assert.equal(store.checking, false);
  assert.equal(store.updateSummary.noUpdate, 1);
});

test('only recognized release pages can be opened from an update', () => {
  assert.deepEqual(decodeUpdates([available]), [available]);
  for (const url of ['file:///tmp/run', 'https://www.nexusmods.com.evil.test/stardewvalley/mods/1',
    'https://github.com/owner/repo/actions', 'https://evil.test@github.com/x/y/releases', 'http://github.com/x/y/releases']) {
    assert.equal(decodeUpdates([{ ...available, url }])[0].url, null);
  }
  const github = 'https://github.com/author/mod/releases/tag/1.0';
  assert.equal(decodeUpdates([{ ...available, url: github + '?key=private' }])[0].url, github);
  assert.throws(() => decodeUpdates([{ ...available, version: 2 }]));
  assert.throws(() => decodeUpdates([{ status: 'installed' }]));
});

const link = 'nxm://stardewvalley/mods/1/files/2';

test('Nexus shows only the active job and never confirms an unverified key', async t => {
  const nexus = useNexusStore();
  const pending = Promise.withResolvers();
  t.mock.method(nexusApi, 'search', () => pending.promise);
  const search = nexus.search('Garden');
  assert.equal(nexus.activity, 'search');
  assert.equal(nexus.busy, true);
  pending.resolve([]);
  await search;
  assert.equal(nexus.activity, null);
  t.mock.method(nexusApi, 'setKey', async () => {});
  t.mock.method(nexusApi, 'keyStatus', async () => { throw { code: 'unexpected' }; });
  const save = nexus.saveKey('sample');
  assert.equal(nexus.activity, 'key');
  await save;
  assert.equal(nexus.error.code, 'unexpected');
  assert.equal(nexus.notice, null);
  assert.equal(nexus.busy, false);
});

test('dependency lookup sends only the selected ID and rejects unsafe destinations', async t => {
  globalThis.window = { crypto: globalThis.crypto };
  globalThis.isTauri = true;
  t.after(() => {
    clearMocks();
    delete globalThis.window;
    delete globalThis.isTauri;
  });
  const page = 'https://www.nexusmods.com/stardewvalley/mods/1915';
  const id = 'Pathoschild.ContentPatcher';
  let reply = page + '?key=secret';
  mockIPC((command, args) => {
    assert.equal(command, 'mod_dependency_page');
    assert.deepEqual(args, { id });
    return reply;
  });
  assert.equal(await modsApi.dependencyPage(id), page);
  for (reply of [null, 'file:///tmp/run', page + '/files/5', 'https://example.org/mods/1']) {
    assert.equal(await modsApi.dependencyPage(id), null);
  }
  assert.equal(dependencySearchTerm(id), 'Content Patcher');
  assert.equal(dependencySearchTerm('Author.New_Mod-Name'), 'New Mod Name');
  assert.equal(dependencySearchTerm('SimpleMod'), 'Simple Mod');
  assert.equal(dependencySearchTerm('/local/path'), '');
});

test('missing dependencies are resolved on demand, shared across copies, and reset on a new scan', async t => {
  const mods = useModsStore();
  const id = 'A.Framework';
  modsApi.list = async () => [mod({ missingDependencies: [id, 'A.Unknown'] }),
    mod({ path: '/game/Mods/Other', missingDependencies: ['a.framework'] })];
  const pending = Promise.withResolvers();
  const lookup = t.mock.method(modsApi, 'dependencyPage', () => pending.promise);
  await mods.refresh('/game');
  assert.equal(await mods.findDependency('A.Installed'), undefined);
  assert.equal(lookup.mock.callCount(), 0);
  const opening = mods.findDependency(id);
  assert.equal(mods.resolvingDependency, 'a.framework');
  assert.equal(await mods.findDependency(id), undefined);
  const page = 'https://www.nexusmods.com/stardewvalley/mods/1';
  pending.resolve(page);
  assert.equal(await opening, page);
  assert.equal(await mods.findDependency('a.framework'), page);
  assert.equal(lookup.mock.callCount(), 1);
  lookup.mock.mockImplementation(async () => null);
  assert.equal(await mods.findDependency('A.Unknown'), null);
  assert.equal(await mods.findDependency('A.Unknown'), null);
  assert.equal(lookup.mock.callCount(), 2);
  await mods.refresh('/game', true);
  assert.equal(mods.dependencyPages.size, 0);
  lookup.mock.mockImplementation(async () => { throw { code: 'modUpdatesUnavailable' }; });
  assert.equal(await mods.findDependency(id), null);
  assert.equal(mods.dependencyPages.size, 0);
  const delayed = Promise.withResolvers();
  lookup.mock.mockImplementation(() => delayed.promise);
  const stale = mods.findDependency(id);
  await mods.refresh('/other');
  delayed.resolve(page);
  assert.equal(await stale, undefined);
  assert.equal(mods.resolvingDependency, null);
  assert.equal(mods.dependencyPages.size, 0);
});

test('disabled dependencies keep distinct copies and enable only the selected eligible folder', async () => {
  const mods = useModsStore();
  const paths = ['/game/Mods/.Pack/Alpha', '/game/Mods/Group/.Alpha', '/game/Mods/.Alpha'];
  modsApi.list = async () => [
    mod({ uniqueId: 'A.Consumer', disabledDependencies: ['a.alpha'] }),
    ...paths.map((path, i) => mod({ path, enabled: false, disabledByParent: i === 0 })),
  ];
  await mods.refresh('/game');
  const copies = mods.disabledById.get('a.alpha');
  assert.deepEqual(copies.map(row => row.path), paths);
  await mods.setEnabled('/game', copies[0], true);
  await mods.setEnabled('/game', copies[1], true);
  assert.deepEqual(calls, ['enabled:/game/Mods/Group/.Alpha:true']);
});

test('a successful Nexus install invalidates the cached dependency scan', async () => {
  const mods = useModsStore();
  useGameStore().selectedPath = '/game';
  const nexus = useNexusStore();
  let installed = false;
  modsApi.list = async () => installed
    ? [mod({ folder: 'Consumer' }), mod()]
    : [mod({ folder: 'Consumer', missingDependencies: ['A.Alpha'] })];
  nexusApi.installFromNxm = async () => {
    installed = true;
    return { folders: ['Alpha'] };
  };
  await mods.refresh('/game');
  assert.deepEqual(mods.mods[0].missingDependencies, ['A.Alpha']);
  await nexus.install('/game', link);
  // Reopen the same game without clicking the manual force-refresh button.
  await mods.refresh('/game');
  assert.deepEqual(mods.mods[0].missingDependencies, []);
  assert.equal(mods.mods.length, 2);
});

// Exercise the real subscribe + take_nxm_links sequence without registering a system protocol.
function mockLinks(t, pending) {
  globalThis.window = { crypto: globalThis.crypto };
  globalThis.isTauri = true;
  t.after(() => {
    clearMocks();
    delete globalThis.window;
    delete globalThis.isTauri;
  });
  mockIPC(cmd => {
    assert.equal(cmd, 'take_nxm_links');
    return pending.splice(0);
  }, { shouldMockEvents: true });
  return async (...urls) => {
    pending.push(...urls);
    await emit('nxm://received');
    await setImmediate();
  };
}

test('startup links wait for discovery, and events during an install are queued only once', async t => {
  const receive = mockLinks(t, [link]);
  const game = useGameStore();
  game.busy = true;
  const nexus = useNexusStore();
  const first = Promise.withResolvers();
  const received = [];
  nexusApi.installFromNxm = async (path, url) => {
    received.push([path, url]);
    if (url === link) await first.promise;
    return { folders: ['Alpha'] };
  };
  await nexus.ensureListening();
  await nexus.ensureListening();
  game.busy = false;
  await setImmediate();
  assert.equal(nexus.error.code, 'nexusNeedsGame');
  assert.deepEqual(received, []);
  game.selectedPath = '/game';
  await setImmediate();
  const next = link + '3';
  await receive(link, next, next);
  assert.deepEqual(received, [['/game', link]]);
  first.resolve();
  await setImmediate();
  assert.deepEqual(received, [['/game', link], ['/game', next]]);
  assert.equal(nexus.error, null);
  assert.equal(nexus.busy, false);
});

test('a link received during search stays with the original game until it can run', async t => {
  const receive = mockLinks(t, []);
  const game = useGameStore();
  game.selectedPath = '/A';
  const nexus = useNexusStore();
  await nexus.ensureListening();
  const search = Promise.withResolvers();
  nexusApi.search = () => search.promise;
  const received = [];
  nexusApi.installFromNxm = async (path, url) => {
    received.push([path, url]);
    return { folders: ['Alpha'] };
  };
  const work = nexus.search('Alpha');
  const receiving = receive(link);
  game.selectedPath = '/B'; // Switch while the IPC call is still in flight.
  await receiving;
  search.resolve([]);
  await work;
  await setImmediate();
  assert.deepEqual(received, []);
  assert.equal(nexus.error.code, 'nexusPendingGame');
  game.selectedPath = '/A';
  await setImmediate();
  assert.deepEqual(received, [['/A', link]]);
});
