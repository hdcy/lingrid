import { beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { createPinia, setActivePinia } from 'pinia';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { emit } from '@tauri-apps/api/event';
import { setImmediate } from 'node:timers/promises';
import { useGameStore } from '../src/features/game/store.ts';
import { nexusApi } from '../src/features/nexus/api.ts';
import { useNexusStore } from '../src/features/nexus/store.ts';
import { modsApi } from '../src/features/mods/api.ts';
import { useModsStore } from '../src/features/mods/store.ts';
import { decodeMod, decodeMods, decodeReport } from '../src/features/mods/types.ts';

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
  missingDependencies: [],
  disabledDependencies: [],
  manifestMissing: false,
  ...overrides,
});

let calls;
beforeEach(() => {
  calls = [];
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

const link = 'nxm://stardewvalley/mods/1/files/2';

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
