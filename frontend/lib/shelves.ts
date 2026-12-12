import {
  filterGames,
  progressLabels,
  trackedPlaytime,
  type Progress,
  gamePassPlans,
  source,
  type Collection,
  type Game,
  type GamePassPlan,
  type Sort,
  type XboxFilter,
} from './model';

export interface Rules {
  progress?: Progress | '';
  platforms: string[];
  genre: string;
  tag: string;
  history: 'any' | 'played' | 'unplayed';
  favorite: boolean;
  uninstalled: boolean;
}
export const emptyRules = (): Rules => ({
  progress: '',
  platforms: [],
  genre: '',
  tag: '',
  history: 'any',
  favorite: false,
  uninstalled: false,
});
export interface Shelf {
  name: string;
  collection: Collection;
  query: string;
  sort: Sort;
  installedOnly: boolean;
  xboxFilter: XboxFilter;
  gamePassPlan: GamePassPlan | 'all';
  rules: Rules;
}

export function labels(r: Rules) {
  return [
    r.progress ? progressLabels[r.progress] : '',
    r.platforms.join(' / '),
    r.genre,
    r.tag,
    r.history === 'played'
      ? 'Played'
      : r.history === 'unplayed'
        ? 'No recorded play'
        : '',
    r.favorite ? 'Favorites' : '',
    r.uninstalled ? 'Not installed' : '',
  ].filter(Boolean);
}

export function matchesRules(game: Game, r: Rules) {
  const played = Boolean(game.last_launched || trackedPlaytime(game));
  return (
    (!r.progress ||
      (game.metadata.activity?.progress ?? 'unsorted') === r.progress) &&
    (!r.platforms.length || r.platforms.includes(source(game))) &&
    (!r.genre || game.metadata.genres.includes(r.genre)) &&
    (!r.tag || game.metadata.tags.includes(r.tag)) &&
    (r.history === 'any' || played === (r.history === 'played')) &&
    (!r.favorite || game.favorite) &&
    (!r.uninstalled || game.installed === false)
  );
}

export function shelfGames(games: Game[], shelf: Shelf) {
  return filterGames(
    games,
    shelf.collection,
    shelf.query,
    shelf.sort,
    shelf.collection !== 'Physical' &&
      shelf.collection !== 'Xbox' &&
      shelf.installedOnly,
    shelf.gamePassPlan,
    shelf.xboxFilter,
  ).filter((game) => matchesRules(game, shelf.rules));
}

export function readShelves(
  storage: Storage,
  collections: Collection[],
): Shelf[] {
  try {
    const data = JSON.parse(storage.getItem('launcher-shelves') ?? '[]');
    if (!Array.isArray(data)) return [];
    return data.filter((s) => {
      const r = s?.rules;
      return (
        r &&
        typeof s.name === 'string' &&
        s.name.trim() &&
        collections.includes(s.collection) &&
        typeof s.query === 'string' &&
        ['recent', 'added', 'playtime', 'name'].includes(s.sort) &&
        typeof s.installedOnly === 'boolean' &&
        ['all', 'pc', 'owned', 'console', 'installed'].includes(s.xboxFilter) &&
        (s.gamePassPlan === 'all' ||
          Object.hasOwn(gamePassPlans, s.gamePassPlan)) &&
        (!r.progress || Object.hasOwn(progressLabels, r.progress)) &&
        typeof r.genre === 'string' &&
        typeof r.tag === 'string' &&
        Array.isArray(r.platforms) &&
        r.platforms.every((v: unknown) => typeof v === 'string') &&
        ['any', 'played', 'unplayed'].includes(r.history) &&
        typeof r.favorite === 'boolean' &&
        typeof r.uninstalled === 'boolean'
      );
    });
  } catch {
    return [];
  }
}

export function readPreferences(storage: Storage): string[] {
  try {
    const keys = JSON.parse(
      storage.getItem('launcher-preferred-copies') ?? '[]',
    );
    return Array.isArray(keys) ? keys.filter((k) => typeof k === 'string') : [];
  } catch {
    return [];
  }
}
