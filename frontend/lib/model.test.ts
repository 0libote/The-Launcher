import { describe, expect, test } from 'bun:test';
import {
  coverFillQueue,
  emptyMetadata,
  filterGames,
  gameAction,
  identity,
  playtime,
  isLaunchable,
  isLegacyDefaultSkin,
  legacyDefaultSkin,
  source,
  t3DarkSkin,
  t3LightSkin,
  type Game,
  type Skin,
} from './model';
import { fixtureGames } from './fixtures';
describe('library browsing', () => {
  test('Most played puts known zero before missing activity', () => {
    const [unknown, zero, played] = fixtureGames(3);
    zero.metadata = { ...zero.metadata, playtime_seconds: 0 };
    played.metadata = { ...played.metadata, playtime_seconds: 3720 };
    expect(
      filterGames([unknown, zero, played], 'All games', '', 'playtime'),
    ).toEqual([played, zero, unknown]);
    expect([undefined, 0, 50, 120, 3720].map(playtime)).toEqual([
      'Unavailable',
      '0 min',
      '<1 min',
      '2 min',
      '1h 2m',
    ]);
  });
  test('legacy listings cannot duplicate a store listing or bypass a plan filter', () => {
    const [base] = fixtureGames(1);
    const legacy: Game = {
      ...base,
      target: { kind: 'game_pass', product_id: '9p8lr42ptrgj' },
    };
    const synced: Game = {
      ...base,
      target: {
        kind: 'xbox_store',
        product_id: '9P8LR42PTRGJ',
        game_pass: true,
        package_id: null,
        package_families: [],
        game_pass_plans: ['pc'],
      },
    };
    expect(filterGames([legacy], 'Game Pass', '', 'name')).toEqual([legacy]);
    expect(filterGames([legacy], 'Game Pass', '', 'name', false, 'pc')).toEqual(
      [],
    );
    expect(filterGames([legacy, synced], 'Game Pass', '', 'name')).toEqual([
      synced,
    ]);
    expect(filterGames([legacy, synced], 'All games', '', 'name')).toEqual([
      legacy,
    ]);
  });
  test('Xbox separates subscription games and keeps console listings browse-only', () => {
    const [base] = fixtureGames(1);
    const consoleGame: Game = {
      ...base,
      installed: false,
      target: {
        kind: 'xbox_store',
        product_id: 'ABCD12340001',
        package_id: null,
        package_families: [],
        console_only: true,
        game_pass: true,
      },
    };
    const owned: Game = {
      ...base,
      installed: false,
      target: {
        kind: 'xbox_store',
        product_id: 'ABCD12340002',
        package_id: null,
        package_families: [],
        account_owned: true,
        game_pass: true,
      },
    };
    const games = [consoleGame, owned];
    expect(filterGames(games, 'Xbox', '', 'name')).toEqual([owned]);
    expect(filterGames(games, 'Game Pass', '', 'name')).toHaveLength(2);
    expect(filterGames(games, 'All games', '', 'name')).toEqual([owned]);
    expect(
      filterGames(games, 'Xbox', '', 'name', false, 'all', 'console'),
    ).toEqual([]);
    expect(
      filterGames(games, 'Xbox', '', 'name', false, 'all', 'owned'),
    ).toEqual([owned]);
    expect(isLaunchable(consoleGame)).toBe(false);
    expect(gameAction(consoleGame).label).toBe('Console only');
  });
  test('combines collection, search, and installation without changing source data', () => {
    const games = fixtureGames();
    games[0].hidden = true;
    const original = games.map(identity);
    expect(filterGames(games, 'All games', '', 'name')).toHaveLength(11);
    expect(filterGames(games, 'Hidden', 'terra', 'name')).toEqual([games[0]]);
    expect(filterGames(games, 'Favorites', 'RPG', 'name', true)).toHaveLength(
      0,
    );
    expect(
      filterGames(games, 'Steam', '', 'name').every(
        (game) => game.target.kind === 'steam',
      ),
    ).toBe(true);
    expect(games.map(identity)).toEqual(original);
  });
  test('sorts recent and retains selection identity across order changes', () => {
    const games = fixtureGames();
    const selected = identity(games[2]);
    expect(filterGames(games, 'Recently played', '', 'recent')[0]).toBe(
      games[0],
    );
    expect(
      filterGames(games, 'All games', '', 'name').find(
        (game) => identity(game) === selected,
      ),
    ).toBe(games[2]);
  });
  test('search matches tags and is case insensitive', () => {
    expect(
      filterGames(fixtureGames(), 'All games', 'DEMO COLLECTION', 'name'),
    ).toHaveLength(12);
  });
  test('retired presets migrate without replacing customized or current skins', () => {
    const previous = {
      background: [9, 9, 11],
      navigation: [16, 16, 19],
      surface: [20, 20, 23],
      raised: [31, 31, 36],
      text: [250, 250, 250],
      muted: [161, 161, 170],
      faint: [138, 138, 147],
      line: [38, 38, 43],
      accent: [244, 114, 182],
      selection: [244, 114, 182],
    } satisfies Skin;
    expect(isLegacyDefaultSkin(previous)).toBe(true);
    expect(isLegacyDefaultSkin({ ...previous, line: [38, 38, 44] })).toBe(
      false,
    );
    expect(isLegacyDefaultSkin(legacyDefaultSkin())).toBe(true);
    expect(isLegacyDefaultSkin(t3LightSkin())).toBe(false);
    expect(isLegacyDefaultSkin(t3DarkSkin())).toBe(false);
    expect(
      isLegacyDefaultSkin({ ...legacyDefaultSkin(), accent: [1, 2, 3] }),
    ).toBe(false);
  });
  test('physical copies keep stable identity and never launch', () => {
    const physical: Game = {
      name: 'Chrono Trigger',
      target: {
        kind: 'physical',
        id: 'ABC-123',
        platform: 'Super Nintendo',
        format: 'Cartridge',
      },
      favorite: false,
      hidden: false,
      installed: null,
      last_launched: null,
      cover: null,
      metadata: {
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
      },
    };
    expect(identity(physical)).toBe('physical:abc-123');
    expect(source(physical)).toBe('Physical');
    expect(isLaunchable(physical)).toBe(false);
    expect(isLaunchable(fixtureGames()[0])).toBe(true);
    expect(gameAction(physical).verb).toBe('Locate');
    const renamed = { ...physical, name: 'Chrono Trigger (repro)' };
    expect(identity(renamed)).toBe(identity(physical));
    const games = [...fixtureGames(), physical];
    expect(filterGames(games, 'All games', 'nintendo', 'name')).toContain(
      physical,
    );
    expect(filterGames(games, 'All games', 'cartridge', 'name')).toContain(
      physical,
    );
    // Manual entries never match store collections.
    expect(filterGames(games, 'Steam', '', 'name')).not.toContain(physical);
  });
});

describe('bulk cover fill queue', () => {
  const game = (over: Partial<Game> & Pick<Game, 'target'>): Game => ({
    name: 'Game',
    favorite: false,
    hidden: false,
    installed: null,
    last_launched: null,
    cover: null,
    metadata: emptyMetadata(),
    ...over,
  });
  test('queues visible digital games missing a cover, including unlinked games', () => {
    const missing = game({ target: { kind: 'steam', app_id: 620 } });
    const linked = game({
      target: {
        kind: 'executable',
        path: '/demo/game',
        arguments: [],
        working_directory: null,
      },
      metadata: { ...emptyMetadata(), steam_app_id: 570 },
    });
    const custom = game({
      target: { kind: 'steam', app_id: 730 },
      cover: 'C:/art/custom.png',
    });
    const hidden = game({
      target: { kind: 'steam', app_id: 400 },
      hidden: true,
    });
    const unlinked = game({
      target: {
        kind: 'executable',
        path: '/demo/other',
        arguments: [],
        working_directory: null,
      },
    });
    expect(coverFillQueue([missing, custom, hidden, unlinked, linked])).toEqual(
      [missing, unlinked, linked],
    );
  });
  test('skips identities already waiting in the queue', () => {
    const missing = game({ target: { kind: 'steam', app_id: 620 } });
    const other = game({ target: { kind: 'steam', app_id: 730 } });
    expect(coverFillQueue([missing, other], [identity(missing)])).toEqual([
      other,
    ]);
  });
});
