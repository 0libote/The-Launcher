import { listen } from '@tauri-apps/api/event';
import { LogicalSize } from '@tauri-apps/api/dpi';
import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  defaultSettings,
  defaultWorkspace,
  type Library,
  type Settings,
  type Target,
  type Workspace,
} from './model';
import { fixtureGames } from './fixtures';
export const desktop =
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
export const windowsDesktop =
  desktop && navigator.userAgent.includes('Windows');
export const demo =
  !desktop && new URLSearchParams(location.search).has('demo');
export interface Snapshot {
  library: Library;
  workspace: Workspace;
  settings: Settings;
  data_path: string;
  warnings?: string[];
}
const asciiLower = (value: string) =>
  value.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
function handle(target: Target): string {
  switch (target.kind) {
    case 'ea':
    case 'battlenet':
    case 'gog':
    case 'ubisoft':
      return target.kind + ':' + target.id;
    case 'steam':
      return `steam:${target.app_id}`;
    case 'epic':
      return `epic:${asciiLower(target.app_name)}`;
    case 'xbox':
      return `xbox:${asciiLower(target.package_id)}`;
    case 'xbox_store':
      return `xbox-store:${target.product_id.toUpperCase()}`;
    case 'game_pass':
      return `gamepass:${asciiLower(target.product_id)}`;
    case 'physical':
      return `physical:${asciiLower(target.id)}`;
    case 'executable':
      return `exe:${navigator.userAgent.includes('Windows') ? asciiLower(target.path) : target.path}`;
  }
}
export function onActivity(callback: (failure: string | null) => void) {
  if (!desktop) return () => {};
  const subscription = listen<string | null>('activity-updated', (event) =>
    callback(event.payload),
  ).catch(() => null);
  return () => {
    void subscription.then((stop) => stop?.());
  };
}
async function native(
  name: string,
  args: Record<string, unknown> = {},
): Promise<unknown> {
  return invoke(name, args);
}
// Keep desktop transport out of components so the same screens can use a server API later.
export async function command<T = unknown>(
  name: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  if (!desktop)
    throw new Error(
      'This action needs the desktop app. Open The Launcher to manage your local library.',
    );
  const target = args.target as Target | undefined;
  const id = target ? handle(target) : undefined;
  let result: unknown;
  switch (name) {
    case 'get_snapshot': {
      const [games, workspace, settings, warnings] = await Promise.all([
        native('library_load'),
        native('workspace_load'),
        native('settings_load'),
        native('startup_warnings'),
      ]);
      result = {
        library: { schema_version: 1, games },
        workspace,
        settings,
        warnings,
        data_path: '',
      };
      break;
    }
    case 'get_library':
      result = { schema_version: 1, games: await native('library_load') };
      break;
    case 'refresh_game_pass': {
      const locale = new Intl.Locale(navigator.language || 'en-US');
      result = await native('import_game_pass', {
        market: locale.maximize().region ?? 'US',
        language: locale.baseName,
        marketOverride: args.market || null,
        force: args.force ?? false,
      });
      break;
    }
    case 'xbox_owned_finish': {
      const locale = new Intl.Locale(navigator.language || 'en-US');
      result = await native(name, {
        code: args.code,
        market: locale.maximize().region ?? 'US',
        language: locale.baseName,
      });
      break;
    }
    case 'steam_activity_refresh':
    case 'xbox_owned_begin':
    case 'xbox_owned_cancel':
    case 'open_store_library':
      result = await native(name, args);
      break;
    case 'save_game':
      result = await native('library_save_game', {
        game: args.game,
        original: args.original ? handle(args.original as Target) : null,
      });
      break;
    case 'update_game': {
      const patch = args.patch as Partial<import('./model').Game>;
      if ('favorite' in patch)
        result = await native('library_set_favorite', {
          handle: id,
          favorite: patch.favorite,
        });
      else if ('hidden' in patch)
        result = await native('library_set_hidden', {
          handle: id,
          hidden: patch.hidden,
        });
      else if (patch.cover === null)
        result = await native('cover_remove', { handle: id });
      else throw new Error('Unsupported game edit.');
      break;
    }
    case 'game_activity':
      result = await native(name, {
        handle: id,
        progress: args.progress,
        minutes: args.minutes,
      });
      break;
    case 'launch_game':
      result = await native('game_launch', { handle: id });
      break;
    case 'remove_game':
      result = await native('library_remove', { handle: id });
      break;
    case 'open_game_link':
      result = await native('game_link_open', {
        handle: id,
        index: args.index,
      });
      break;
    case 'save_workspace':
      result = await native('workspace_save', args);
      break;
    case 'save_preferences':
      result = await native('preferences_save', args);
      break;
    case 'save_settings':
      result = await native('settings_save', args);
      break;
    case 'open_library_folder':
      result = await native('data_folder_open');
      break;
    case 'pick_path':
      result = await native(
        args.kind === 'folder'
          ? 'pick_folder'
          : args.kind === 'image'
            ? 'pick_image'
            : 'pick_executable',
      );
      break;
    case 'import_games': {
      const source = args.source as string;
      if (['gog', 'ubisoft connect', 'ea', 'battle.net'].includes(source)) {
        result = await native('import_installed_store', {
          store:
            source === 'ubisoft connect' ? 'ubisoft' : source.replace('.', ''),
        });
        break;
      }
      const input =
        source === 'steam'
          ? {
              root: args.root,
              account_id: args.accountId,
              api_key: args.apiKey,
            }
          : source === 'epic'
            ? { manifest_dir: args.root }
            : { resolve_products: args.resolveProducts ?? true };
      result = await native(`import_${source}`, { input });
      break;
    }
    case 'search_metadata':
      result = await native('metadata_search', args);
      break;
    case 'fetch_metadata': {
      const appId =
        args.appId ??
        (target?.kind === 'steam' ? target.app_id : args.linkedId);
      result = await native('metadata_fetch', {
        input: {
          handle: id,
          app_id: appId ?? null,
          replace: args.replace ?? false,
          covers_only: args.coversOnly ?? false,
          api_key: args.key || null,
        },
      });
      break;
    }
    case 'choose_cover': {
      const path = await native('pick_image');
      result = path
        ? await native('cover_set_local', { handle: id, path })
        : null;
      break;
    }
    case 'artwork_choices': {
      const appId = target?.kind === 'steam' ? target.app_id : args.linkedId;
      if (!appId)
        throw new Error(
          'Find a Steam match for this game before browsing artwork.',
        );
      result = await native('metadata_image_choices', {
        appId,
        kind: args.kind,
        provider: args.provider ?? 'Steam',
        apiKey: args.key || null,
      });
      break;
    }
    case 'set_artwork':
      result = await native('metadata_apply_image', {
        handle: id,
        kind: args.kind,
        choice: args.choice,
      });
      break;
    case 'read_cover': {
      const thumb = (await native('artwork_thumbnail', {
        handle: id,
        kind: args.kind ?? 'cover',
      })) as { mime: string; image_base64: string } | null;
      result = thumb ? `data:${thumb.mime};base64,${thumb.image_base64}` : null;
      break;
    }
    case 'preview_artwork': {
      const thumb = (await native('artwork_preview', {
        choice: args.choice,
      })) as { mime: string; image_base64: string };
      result = `data:${thumb.mime};base64,${thumb.image_base64}`;
      break;
    }
    case 'backup_library': {
      const path = await native('pick_save_file', {
        title: 'Export library backup',
        fileName: 'the-launcher-backup.json',
      });
      result = path ? await native('backup_export', { path }) : null;
      break;
    }
    case 'restore_library': {
      const path = await native('pick_file', {
        title: 'Choose a library backup',
      });
      result = path ? await native('backup_import', { path }) : null;
      break;
    }
    case 'clean_artwork_cache':
      result = await native('artwork_cleanup');
      break;
    default:
      throw new Error(`Unknown desktop action: ${name}`);
  }
  return result as T;
}
export type WindowAction = 'minimize' | 'toggleMaximize' | 'close';
/** Frameless window controls. No-ops outside the desktop app. */
export async function windowAction(action: WindowAction): Promise<void> {
  if (!desktop) return;
  const win = getCurrentWindow();
  if (action === 'minimize') await win.minimize();
  else if (action === 'toggleMaximize') await win.toggleMaximize();
  else await win.close();
}
export async function windowMaximized(): Promise<boolean> {
  if (!desktop) return false;
  return getCurrentWindow().isMaximized();
}
/** Resolves to a no-op unlisten function outside the desktop app. */
export function onWindowResized(handler: () => void): Promise<() => void> {
  if (!desktop) return Promise.resolve(() => {});
  return getCurrentWindow().onResized(handler);
}
export function demoSnapshot(): Snapshot {
  let library: Library = {
    schema_version: 1,
    games: fixtureGames(
      Math.min(
        10000,
        Math.max(
          0,
          Number(new URLSearchParams(location.search).get('count') ?? 12),
        ),
      ),
    ),
  };
  try {
    const saved = sessionStorage.getItem('launcher-demo');
    if (saved) library = JSON.parse(saved);
  } catch {
    /* An invalid demo fixture can be discarded. */
  }
  return {
    library,
    workspace: defaultWorkspace(),
    settings: defaultSettings(),
    data_path: 'Browser demo — separate from your library',
  };
}

export async function restoreWindowSize() {
  if (!desktop) return;
  try {
    const saved = JSON.parse(localStorage.getItem('launcher-window') ?? 'null');
    if (!saved) return;
    const win = getCurrentWindow();
    if (Number.isFinite(saved.width) && Number.isFinite(saved.height)) {
      await win.setSize(
        new LogicalSize(
          Math.max(760, Math.min(screen.availWidth, saved.width)),
          Math.max(560, Math.min(screen.availHeight, saved.height)),
        ),
      );
    }
    if (saved.maximized === true) await win.maximize();
  } catch {
    // Window preferences must never block library startup.
  }
}

export function rememberWindowSize(maximized: boolean) {
  if (!desktop || window.innerWidth < 760 || window.innerHeight < 560) return;
  try {
    const key = 'launcher-window';
    const size = maximized
      ? JSON.parse(localStorage.getItem(key) ?? '{}')
      : { width: window.innerWidth, height: window.innerHeight };
    localStorage.setItem(key, JSON.stringify({ ...size, maximized }));
  } catch {
    // Storage may be unavailable.
  }
}
