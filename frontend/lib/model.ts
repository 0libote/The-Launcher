export const gamePassPlans = {
  pc: 'PC Game Pass',
  essential: 'Essential',
  premium: 'Premium',
  ultimate: 'Ultimate',
} as const;
export type GamePassPlan = keyof typeof gamePassPlans;

export type Target =
  | {
      kind: 'executable';
      path: string;
      arguments: string[];
      working_directory: string | null;
    }
  | { kind: 'ea'; id: string; path: string }
  | { kind: 'battlenet'; id: string }
  | { kind: 'gog'; id: number; path: string }
  | { kind: 'ubisoft'; id: number }
  | { kind: 'steam'; app_id: number }
  | {
      kind: 'epic';
      app_name: string;
      catalog_namespace: string;
      catalog_item_id: string;
    }
  | { kind: 'xbox'; package_id: string; product_id?: string }
  | {
      kind: 'xbox_store';
      product_id: string;
      package_id: string | null;
      package_families: string[];
      game_pass: boolean;
      account_owned?: boolean;
      console_only?: boolean;
      game_pass_plans?: GamePassPlan[];
    }
  | { kind: 'game_pass'; product_id: string }
  // Non-launchable owned copy (physical cartridge/disc, retro tape). The
  // catalogue `id` is generated once by the UI (UUID) and never changes, so
  // renames and platform corrections keep the same entry identity.
  | { kind: 'physical'; id: string; platform: string; format: string };
export const progressLabels = {
  unsorted: 'Unsorted',
  backlog: 'Backlog',
  playing: 'Playing',
  paused: 'Paused',
  completed: 'Completed',
  dropped: 'Dropped',
} as const;
export type Progress = keyof typeof progressLabels;
export interface Activity {
  progress: Progress;
  launches: number;
  tracked_seconds: number;
  sessions: {
    started_at: number;
    seconds: number | null;
    origin: 'detected' | 'direct' | 'manual' | 'store';
  }[];
}
export function trackedPlaytime(game: Game) {
  const local = game.metadata.activity?.tracked_seconds ?? 0;
  const store = game.metadata.playtime_seconds;
  return local ? Math.max(local, store ?? 0) : store;
}
export interface Metadata {
  activity?: Activity;
  playtime_seconds?: number;
  achievements?: [number, number];
  steam_app_id?: number | null;
  store_cover?: string;
  generated_cover?: boolean;
  description: string;
  developers: string[];
  publishers: string[];
  genres: string[];
  features: string[];
  tags: string[];
  links: string[];
  age_rating: string;
  series: string;
  critic_score: number | null;
  release_date: string;
  background?: string | null;
  logo?: string | null;
  sources: Record<string, string>;
}
export interface Game {
  name: string;
  target: Target;
  favorite: boolean;
  hidden: boolean;
  installed: boolean | null;
  last_launched: number | null;
  cover?: string | null;
  metadata: Metadata;
}
export interface Library {
  schema_version: number;
  games: Game[];
}
export type View = 'grid' | 'list' | 'shelf';
export type Collection =
  | 'All games'
  | 'Favorites'
  | 'Recently played'
  | 'PC'
  | 'Physical'
  | 'EA'
  | 'Battle.net'
  | 'GOG'
  | 'Ubisoft Connect'
  | 'Steam'
  | 'Epic'
  | 'Xbox'
  | 'Game Pass'
  | 'Hidden';
export type Sort = 'playtime' | 'name' | 'recent' | 'added';
export interface Layout {
  navigation: 'left' | 'right' | 'hidden';
  details: 'modal' | 'right' | 'hidden';
  tools: 'top' | 'bottom';
  view: View;
  tile_width: number;
  navigation_width: number;
  details_width: number;
  show_shortcuts: boolean;
}
export type Skin = Record<
  | 'background'
  | 'navigation'
  | 'surface'
  | 'raised'
  | 'text'
  | 'muted'
  | 'faint'
  | 'line'
  | 'accent'
  | 'selection',
  [number, number, number]
>;
export interface Workspace {
  version: number;
  active: number;
  layouts: { name: string; layout: Layout; skin: Skin }[];
}
export interface Settings {
  track_external?: boolean;
  automatic: boolean;
  download_text: boolean;
  download_cover: boolean;
  download_background: boolean;
  download_logo: boolean;
  artwork_provider: 'Steam' | 'SteamGridDb';
}
export const emptyMetadata = (): Metadata => ({
  description: '',
  developers: [],
  publishers: [],
  genres: [],
  features: [],
  tags: [],
  links: [],
  age_rating: '',
  series: '',
  critic_score: null,
  release_date: '',
  sources: {},
});
export const defaultSettings = (): Settings => ({
  track_external: true,
  automatic: true,
  download_text: true,
  download_cover: true,
  download_background: true,
  download_logo: false,
  artwork_provider: 'Steam',
});
const previousLightSkin = (): Skin => ({
  background: [252, 252, 252],
  navigation: [250, 250, 250],
  surface: [255, 255, 255],
  raised: [244, 244, 245],
  text: [24, 24, 27],
  muted: [82, 82, 91],
  faint: [113, 113, 122],
  line: [228, 228, 231],
  accent: [219, 39, 119],
  selection: [219, 39, 119],
});
export const t3LightSkin = (): Skin => ({
  background: [248, 249, 250],
  navigation: [239, 241, 243],
  surface: [255, 255, 255],
  raised: [230, 234, 237],
  text: [23, 28, 33],
  muted: [70, 81, 92],
  faint: [95, 107, 117],
  line: [220, 225, 229],
  accent: [0, 113, 92],
  selection: [0, 113, 92],
});
export const legacyDefaultSkin = (): Skin => ({
  background: [16, 20, 32],
  navigation: [21, 26, 40],
  surface: [29, 35, 51],
  raised: [38, 46, 64],
  text: [243, 240, 232],
  muted: [160, 171, 190],
  faint: [132, 145, 165],
  line: [49, 59, 80],
  accent: [255, 151, 124],
  selection: [159, 222, 204],
});
function matchesSkin(skin: Skin, preset: Skin) {
  return (Object.keys(preset) as (keyof Skin)[]).every(
    (key) => skin[key].join() === preset[key].join(),
  );
}
export function isLegacyDefaultSkin(skin: Skin): boolean {
  return [legacyDefaultSkin(), previousDarkSkin(), previousLightSkin()].some(
    (preset) => matchesSkin(skin, preset),
  );
}
const previousDarkSkin = (): Skin => ({
  background: [9, 9, 11],
  navigation: [16, 16, 19],
  surface: [20, 20, 23],
  raised: [31, 31, 36],
  text: [250, 250, 250],
  muted: [161, 161, 170],
  // #8a8a93 keeps secondary text at 4.5:1 on the dark canvas and rail.
  faint: [138, 138, 147],
  line: [38, 38, 43],
  accent: [244, 114, 182],
  selection: [244, 114, 182],
});
export const t3DarkSkin = (): Skin => ({
  background: [18, 20, 23],
  navigation: [25, 28, 32],
  surface: [32, 36, 41],
  raised: [44, 50, 57],
  text: [244, 246, 248],
  muted: [177, 186, 196],
  faint: [148, 159, 174],
  line: [48, 53, 59],
  accent: [112, 230, 193],
  selection: [112, 230, 193],
});
export function skinPreset(skin: Skin) {
  if (matchesSkin(skin, t3LightSkin())) return 'light';
  if (matchesSkin(skin, t3DarkSkin())) return 'dark';
  return null;
}
export const defaultWorkspace = (): Workspace => ({
  version: 1,
  active: 0,
  layouts: [
    {
      name: 'My library',
      layout: {
        navigation: 'left',
        details: 'modal',
        tools: 'top',
        view: 'grid',
        tile_width: 180,
        navigation_width: 232,
        details_width: 300,
        show_shortcuts: true,
      },
      // Dark-first like Steam/Playnite; the shell migrates this with the
      // active appearance on first load.
      skin: t3DarkSkin(),
    },
  ],
});
export function source(game: Game) {
  return (
    {
      executable: 'PC',
      ea: 'EA',
      battlenet: 'Battle.net',
      gog: 'GOG',
      ubisoft: 'Ubisoft Connect',
      steam: 'Steam',
      epic: 'Epic',
      xbox: 'Xbox',
      xbox_store: 'Xbox',
      game_pass: 'Game Pass',
      physical: 'Physical',
    } as const
  )[game.target.kind];
}

export type XboxFilter = 'all' | 'owned' | 'console' | 'pc' | 'installed';
export function isConsoleOnly(game: Game) {
  return game.target.kind === 'xbox_store' && game.target.console_only === true;
}
export function missingLocalInstall(game: Game) {
  return (
    (game.target.kind === 'ea' ||
      game.target.kind === 'battlenet' ||
      game.target.kind === 'gog' ||
      game.target.kind === 'ubisoft') &&
    game.installed !== true
  );
}
export function isLaunchable(game: Game): boolean {
  if (missingLocalInstall(game)) return false;
  return game.target.kind !== 'physical' && !isConsoleOnly(game);
}

export function gameAction(game: Game) {
  if (missingLocalInstall(game))
    return {
      verb: 'View',
      label: 'Reinstall in ' + source(game) + ' and refresh',
      icon: 'refresh',
    } as const;
  if (isConsoleOnly(game))
    return { verb: 'View', label: 'Console only', icon: 'shelf' } as const;
  if (game.target.kind === 'game_pass')
    return {
      verb: 'Play',
      label: 'Open in Xbox app',
      icon: 'download',
    } as const;
  if (game.target.kind === 'physical')
    return {
      verb: 'Locate',
      label: 'Physical copy — find it on your shelf',
      icon: 'shelf',
    } as const;
  if (game.installed !== false || game.target.kind === 'executable')
    return { verb: 'Play', label: 'Play game', icon: 'play' } as const;
  const store =
    game.target.kind === 'xbox'
      ? 'Microsoft Store'
      : game.target.kind === 'xbox_store'
        ? 'Xbox'
        : source(game);
  return {
    verb: 'Install',
    label: `Install with ${store}`,
    icon: 'download',
  } as const;
}
// A target identifies the entry independently of the currently sorted/filtered view.
export const asciiLower = (value: string) =>
  value.replace(/[A-Z]/g, (letter) => letter.toLowerCase());
export function identity(game: Game): string {
  const target = game.target;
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
      return `executable:${target.path}`;
  }
}
/** Unlinked digital entries can use the store poster or a unique title match. */
export function canFetchMetadata(game: Game) {
  return game.target.kind !== 'physical' || Boolean(game.metadata.steam_app_id);
}
export function coverFillQueue(
  games: Game[],
  queued: Iterable<string> = [],
): Game[] {
  const skip = new Set(queued);
  return games.filter(
    (game) =>
      !game.hidden &&
      !skip.has(identity(game)) &&
      canFetchMetadata(game) &&
      !game.metadata.generated_cover &&
      game.cover == null,
  );
}
export function filterGames(
  games: Game[],
  collection: Collection,
  query: string,
  sort: Sort,
  installedOnly = false,
  gamePassPlan: GamePassPlan | 'all' = 'all',
  xboxFilter: XboxFilter = 'all',
): Game[] {
  const term = query.trim().toLocaleLowerCase();
  // A pre-merge library can contain both manual and synced listings.
  const storeIds =
    collection === 'Game Pass'
      ? new Set(
          games.flatMap(({ target }) =>
            target.kind === 'xbox_store'
              ? [target.product_id.toUpperCase()]
              : [],
          ),
        )
      : null;
  const result = games.filter((game) => {
    if (collection === 'Hidden' ? !game.hidden : game.hidden) return false;
    if (
      game.target.kind === 'game_pass' &&
      storeIds &&
      (gamePassPlan !== 'all' ||
        storeIds.has(game.target.product_id.toUpperCase()))
    )
      return false;
    if (collection === 'Favorites' && !game.favorite) return false;
    if (collection === 'Recently played' && !game.last_launched) return false;
    if (
      collection === 'Game Pass' &&
      game.target.kind !== 'game_pass' &&
      (game.target.kind !== 'xbox_store' ||
        !game.target.game_pass ||
        (gamePassPlan !== 'all' &&
          !game.target.game_pass_plans?.includes(gamePassPlan)))
    )
      return false;
    if (
      game.target.kind === 'xbox_store' &&
      (collection === 'All games' || collection === 'Xbox') &&
      (!game.target.package_id ||
        (collection === 'Xbox' && game.target.game_pass)) &&
      !game.target.account_owned
    )
      return false;
    if (
      [
        'PC',
        'Steam',
        'Epic',
        'Xbox',
        'Physical',
        'EA',
        'Battle.net',
        'GOG',
        'Ubisoft Connect',
      ].includes(collection) &&
      source(game) !== collection
    )
      return false;
    if (collection === 'Xbox') {
      const target = game.target;
      if (
        xboxFilter === 'owned' &&
        (target.kind !== 'xbox_store' || !target.account_owned)
      )
        return false;
      if (xboxFilter === 'console' && !isConsoleOnly(game)) return false;
      if (xboxFilter === 'pc' && isConsoleOnly(game)) return false;
      if (xboxFilter === 'installed' && !game.installed) return false;
    }
    if (installedOnly && game.installed !== true) return false;
    const extra =
      game.target.kind === 'physical'
        ? [game.target.platform, game.target.format]
        : [];
    return (
      !term ||
      [
        game.name,
        game.metadata.series,
        ...game.metadata.developers,
        ...game.metadata.publishers,
        ...extra,
        ...game.metadata.genres,
        ...game.metadata.tags,
      ].some((text) => text.toLocaleLowerCase().includes(term))
    );
  });
  if (sort === 'name') result.sort((a, b) => a.name.localeCompare(b.name));
  if (sort === 'playtime')
    result.sort(
      (a, b) =>
        (trackedPlaytime(b) ?? -1) - (trackedPlaytime(a) ?? -1) ||
        a.name.localeCompare(b.name),
    );
  if (sort === 'recent')
    result.sort(
      (a, b) =>
        (b.last_launched ?? 0) - (a.last_launched ?? 0) ||
        a.name.localeCompare(b.name),
    );
  if (sort === 'added') result.reverse();
  return result;
}
export function playtime(seconds?: number): string {
  if (seconds == null) return 'Unavailable';
  if (seconds > 0 && seconds < 60) return '<1 min';
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return minutes + ' min';
  return (
    Math.floor(minutes / 60) +
    'h' +
    (minutes % 60 ? ' ' + (minutes % 60) + 'm' : '')
  );
}
export function lastPlayed(timestamp: number | null): string {
  if (!timestamp) return 'No date recorded';
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(
    new Date(timestamp * 1000),
  );
}
