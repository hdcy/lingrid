import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { openUrl } from '@tauri-apps/plugin-opener';

export async function openExternal(url: string) {
  if (!isTauri()) throw { code: 'desktopRequired' } satisfies AppError;
  await openUrl(url);
}

/** Stores subscribe once for the lifetime of this window. Subscribe before draining startup links. */
export async function onDesktopEvent(name: string, handle: (data: unknown) => void, ready?: () => Promise<void>) {
  if (!isTauri()) return;
  await listen(name, event => handle(event.payload));
  await ready?.();
}

export interface AppError { code: string; detail?: string | null }

export function normalizeError(error: unknown): AppError {
  if (typeof error === 'object' && error !== null && 'code' in error && typeof error.code === 'string') {
    return { code: error.code, detail: 'detail' in error && typeof error.detail === 'string' ? error.detail : null };
  }
  return { code: 'unexpected', detail: error instanceof Error ? error.message : String(error) };
}

export async function call<T>(command: string, args: Record<string, unknown> | undefined, decode: (value: unknown) => T): Promise<T> {
  if (!isTauri()) throw { code: 'desktopRequired' } satisfies AppError;
  try {
    return decode(await invoke<unknown>(command, args));
  } catch (error) {
    throw normalizeError(error);
  }
}
