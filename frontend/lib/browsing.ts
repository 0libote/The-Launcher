import {
  identity,
  trackedPlaytime,
  isConsoleOnly,
  source,
  type Collection,
  type Game,
  type Sort,
} from './model';

export function readBrowsing(storage: Storage, collections: Collection[]) {
  try {
    const saved = JSON.parse(storage.getItem('launcher-browsing') ?? 'null');
    if (!saved || !collections.includes(saved.collection)) return;
    const sort: Sort =
      saved.sort === 'playtime' ||
      saved.sort === 'recent' ||
      saved.sort === 'added'
        ? saved.sort
        : 'name';
    return {
      collection: saved.collection as Collection,
      shelf: typeof saved.shelf === 'string' ? saved.shelf : '',
      sort,
      installedOnly: saved.installedOnly === true,
      separate: saved.separate === true,
      selectedKey:
        typeof saved.selectedKey === 'string'
          ? String(saved.selectedKey)
          : null,
      scroll: Number.isFinite(saved.scroll) ? Math.max(0, saved.scroll) : 0,
      limit: Number.isSafeInteger(saved.limit) ? Math.max(80, saved.limit) : 80,
    };
  } catch {
    return;
  }
}

// Keep edition names and sequel numbers when matching platform variants.
function copyTitle(game: Game) {
  const title = game.name.trim().toLowerCase();
  if (game.target.kind !== 'xbox_store') return title;
  return (
    title
      .replace(/[\u00ae\u2122\u00a9]/g, '')
      .replace(
        /(?:\s+|\s*[-:\u2013]\s*|\s*\()(?:for )?(?:windows(?: 10)?(?: edition)?|pc|xbox one|xbox series x\|s)\)?$/,
        '',
      )
      .trim() || title
  );
}

export function copyPlatform(game: Game) {
  if (game.target.kind !== 'xbox_store') return source(game);
  if (!isConsoleOnly(game)) return 'Xbox PC';
  return game.name.match(/Xbox (?:One|Series X\|S)/i)?.[0] ?? 'Xbox console';
}

export function groupCopies(games: Game[]) {
  const titles = new Map<string, Game[]>();
  for (const game of games) {
    if (
      ![
        'Steam',
        'Epic',
        'Xbox',
        'GOG',
        'Ubisoft Connect',
        'EA',
        'Battle.net',
      ].includes(source(game))
    )
      continue;
    const title = copyTitle(game);
    const copies = titles.get(title);
    if (copies) copies.push(game);
    else titles.set(title, [game]);
  }
  const groups = new Map<Game, Game[]>();
  for (const copies of titles.values()) {
    if (
      copies.length < 2 ||
      new Set(copies.map(copyPlatform)).size !== copies.length
    )
      continue;
    const ids = copies
      .map((game) =>
        game.target.kind === 'steam'
          ? game.target.app_id
          : game.metadata.steam_app_id,
      )
      .filter(Boolean);
    if (new Set(ids).size > 1) continue;
    for (const copy of copies) groups.set(copy, copies);
  }
  return groups;
}

export function representatives(
  games: Game[],
  groups: Map<Game, Game[]>,
  selectedKey: string | null,
  sort: Sort = 'name',
  preferred: ReadonlySet<string> = new Set(),
) {
  return games.flatMap((game) => {
    const copies = groups.get(game);
    if (!copies) return game;
    if (copies[0] !== game) return [];
    return (
      copies.find((copy) => identity(copy) === selectedKey) ??
      copies.find((copy) => preferred.has(identity(copy))) ??
      (sort === 'playtime' && trackedPlaytime(game) != null
        ? game
        : undefined) ??
      copies.find((copy) => copy.installed) ??
      copies.find((copy) => !isConsoleOnly(copy)) ??
      game
    );
  });
}

export function refreshSummary(before: Game[], after: Game[], store: string) {
  const belongs = (game: Game) =>
    store === 'Game Pass'
      ? game.target.kind === 'xbox_store' && game.target.game_pass
      : source(game) === store;
  const catalogueOnly = (game: Game) =>
    store === 'Xbox' &&
    game.target.kind === 'xbox_store' &&
    !game.target.account_owned &&
    !game.target.package_id;
  const previous = new Map(
    before.filter(belongs).map((game) => [identity(game), game]),
  );
  let added = 0,
    installed = 0,
    uninstalled = 0;
  for (const game of after.filter(belongs)) {
    const key = identity(game);
    const old =
      previous.get(key) ??
      (game.target.kind === 'xbox_store' && game.target.package_id
        ? previous.get('xbox:' + game.target.package_id.toLowerCase())
        : undefined);
    previous.delete(key);
    if (!old) {
      if (!catalogueOnly(game)) added++;
    } else if (old.installed !== true && game.installed === true) installed++;
    else if (old.installed === true && game.installed === false) uninstalled++;
    else if (catalogueOnly(old) && !catalogueOnly(game)) added++;
  }
  return (
    [
      added && `${added} added`,
      installed && `${installed} installed`,
      uninstalled && `${uninstalled} no longer installed`,
      store === 'Game Pass' &&
        previous.size &&
        `${previous.size} left Game Pass`,
    ]
      .filter(Boolean)
      .join(' · ') || 'No library changes'
  );
}
