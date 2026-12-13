import { test, expect } from '@playwright/test';
import { fixtureGames } from '../frontend/lib/fixtures';
import { defaultSettings, defaultWorkspace } from '../frontend/lib/model';
import { readFileSync } from 'node:fs';

test('desktop screens send supported commands and apply returned library state', async ({
  page,
}) => {
  const games = fixtureGames(2);
  // A cover-less Steam entry gives the bulk cover fill real work to do.
  games[1].cover = null;
  await page.addInitScript(
    ({ games, workspace, settings }) => {
      const state = { games, workspace, settings };
      const calls: { name: string; args: Record<string, any> }[] = [];
      (window as any).__calls = calls;
      (window as any).__TAURI_INTERNALS__ = {
        invoke: async (name: string, args: Record<string, any> = {}) => {
          calls.push({ name, args });
          switch (name) {
            case 'library_load':
              return structuredClone(state.games);
            case 'workspace_load':
              return structuredClone(state.workspace);
            case 'settings_load':
              return structuredClone(state.settings);
            case 'startup_warnings':
              return [];
            case 'library_set_favorite':
              state.games[0].favorite = args.favorite;
              return structuredClone(state.games[0]);
            case 'library_save_game':
              state.games[0].name = args.game.name;
              state.games[0].metadata.tags = args.game.metadata.tags;
              return structuredClone(state.games[0]);
            case 'metadata_search':
              return [{ app_id: 620, name: 'Matching game' }];
            case 'artwork_thumbnail':
              return null;
            case 'metadata_fetch':
              if (args.input.covers_only) {
                state.games[1].cover = 'filled.png';
                return { game: structuredClone(state.games[1]), warnings: [] };
              }
              if ((window as any).__holdFetch)
                return new Promise((resolve) => {
                  (window as any).__releaseFetch = () =>
                    resolve({
                      game: structuredClone(state.games[0]),
                      warnings: [],
                    });
                });
              state.games[0].metadata.description = 'Fetched description';
              return { game: structuredClone(state.games[0]), warnings: [] };
            case 'game_launch':
              state.games[0].last_launched = 1794000000;
              return { launched: true, dispatched: 'fixture' };
            case 'preferences_save':
              state.workspace = args.workspace;
              state.settings = args.settings;
              return null;
            case 'workspace_save':
              state.workspace = args.workspace;
              return structuredClone(state.workspace);
            case 'settings_save':
              state.settings = args.settings;
              return structuredClone(state.settings);
            case 'artwork_cleanup':
              return { removed: 2, errors: [] };
            default:
              throw new Error(`Unexpected native command: ${name}`);
          }
        },
      };
    },
    {
      games,
      workspace: defaultWorkspace(),
      settings: { ...defaultSettings(), automatic: false },
    },
  );
  await page.goto('/');
  await page.getByRole('button', { name: 'Terraria', exact: true }).click();
  await page
    .getByRole('button', { name: 'Remove from favorites', exact: true })
    .click();
  await page.getByRole('button', { name: 'Edit game', exact: true }).click();
  await page
    .getByLabel('Game name', { exact: true })
    .fill('A renamed native game');
  await page.getByRole('button', { name: 'Save game', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'A renamed native game', exact: true }),
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Find metadata', exact: true })
    .click();
  await page.getByRole('button', { name: 'Search', exact: true }).click();
  await page.getByRole('button', { name: /Matching game/ }).click();
  await expect(
    page.getByText('Fetched description', { exact: true }),
  ).toBeVisible();
  await page.getByRole('button', { name: 'Play game', exact: true }).click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('status')).toContainText('Launch request sent');
  await page.getByRole('button', { name: 'Preferences', exact: true }).click();
  await page.getByLabel('Navigation', { exact: true }).selectOption('right');
  await page
    .getByRole('button', { name: 'Save preferences', exact: true })
    .click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.locator('.app-shell')).toHaveClass(/nav-right/);
  // A completed old request must leave a newly opened editor intact.
  await page
    .getByRole('button', { name: 'A renamed native game', exact: true })
    .click();
  await page
    .getByRole('button', { name: 'Find metadata', exact: true })
    .click();
  await page.getByRole('button', { name: 'Search', exact: true }).click();
  await page.evaluate(() => {
    (window as any).__holdFetch = true;
  });
  await page.getByRole('button', { name: /Matching game/ }).click();
  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Add game', exact: true }).click();
  await page
    .getByLabel('Game name', { exact: true })
    .fill('Unfinished new game');
  await page.evaluate(() => {
    (window as any).__releaseFetch();
  });
  await expect(
    page.getByRole('dialog', { name: 'Add a game', exact: true }),
  ).toBeVisible();
  await expect(page.getByLabel('Game name', { exact: true })).toHaveValue(
    'Unfinished new game',
  );
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  // Bulk cover fill fetches only the cover-less Steam entry, cover-only.
  await page.getByRole('button', { name: 'Preferences', exact: true }).click();
  await page.getByRole('tab', { name: 'Metadata' }).click();
  await page.getByRole('button', { name: 'Fill missing covers' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.getByRole('status')).toContainText(
    'Filled 1 missing cover',
  );
  await page.getByRole('button', { name: 'Preferences', exact: true }).click();
  await page.getByRole('tab', { name: 'Library & backups' }).click();
  await page
    .getByRole('button', { name: 'Clean unused artwork cache' })
    .click();
  await page.getByRole('button', { name: 'Remove unused artwork' }).click();
  await expect(page.getByRole('dialog').getByRole('status')).toContainText(
    'Removed 2 unused artwork files',
  );
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  const calls = (await page.evaluate(() => (window as any).__calls)) as {
    name: string;
    args: Record<string, any>;
  }[];
  const registered = readFileSync('src/main.rs', 'utf8');
  for (const call of calls)
    expect(registered).toContain(`desktop::${call.name},`);
  expect(
    calls.find((call) => call.name === 'library_set_favorite')?.args,
  ).toEqual({ handle: 'exe:/demo/terraria', favorite: false });
  expect(
    calls.find((call) => call.name === 'library_save_game')?.args.original,
  ).toBe('exe:/demo/terraria');
  expect(
    calls.find((call) => call.name === 'metadata_fetch')?.args.input,
  ).toMatchObject({
    handle: 'exe:/demo/terraria',
    app_id: 620,
    replace: false,
  });
  expect(calls.find((call) => call.name === 'game_launch')?.args.handle).toBe(
    'exe:/demo/terraria',
  );
  const coverFills = calls.filter(
    (call) => call.name === 'metadata_fetch' && call.args.input.covers_only,
  );
  expect(coverFills).toHaveLength(1);
  expect(coverFills[0].args.input).toMatchObject({
    handle: 'steam:620',
    app_id: 620,
    replace: false,
    covers_only: true,
  });
  expect(calls.find((call) => call.name === 'artwork_cleanup')).toBeTruthy();
});

test('Windows tracks Game Pass installs and shows newly synced Xbox purchases', async ({
  page,
}) => {
  await page.clock.install();
  await page.addInitScript(
    ({ game, workspace, settings }) => {
      Object.defineProperty(navigator, 'userAgent', { value: 'Windows' });
      let games: (typeof game)[] = [game];
      let installRequested = false;
      let installFinished = false;
      const calls: { name: string; args: Record<string, unknown> }[] = [];
      Object.assign(window, {
        storeCalls: calls,
        finishInstallation() {
          installFinished = true;
        },
        __TAURI_INTERNALS__: {
          async invoke(name: string, args: Record<string, unknown> = {}) {
            calls.push({ name, args });
            switch (name) {
              case 'library_load':
                return structuredClone(games);
              case 'workspace_load':
                return workspace;
              case 'settings_load':
                return settings;
              case 'startup_warnings':
                return [];
              case 'import_epic':
                return { added: 0, total: games.length, warnings: [] };
              case 'import_xbox':
                if (installRequested && installFinished) {
                  const title = games.find(
                    (entry) => entry.target.kind === 'xbox_store',
                  );
                  if (title?.target.kind === 'xbox_store') {
                    title.target.package_id = 'example_pc!Game';
                    title.installed = true;
                  }
                }
                return { added: 0, total: games.length, warnings: [] };
              case 'artwork_thumbnail':
                return null;
              case 'import_game_pass':
                if (args.force) return true;
                return new Promise((resolve) => {
                  Object.assign(window, {
                    finishCatalog() {
                      games = [
                        ...games,
                        {
                          ...game,
                          name: 'Catalog game',
                          target: {
                            kind: 'xbox_store',
                            product_id: '9P8LR42PTRGJ',
                            package_id: null,
                            package_families: ['example_pc'],
                            game_pass: true,
                            game_pass_plans: ['pc', 'ultimate'],
                          },
                          installed: false,
                          last_launched: null,
                        },
                        {
                          ...game,
                          name: 'Catalog game (Xbox One)',
                          installed: false,
                          last_launched: null,
                          target: {
                            kind: 'xbox_store',
                            product_id: 'ABCD12340001',
                            package_id: null,
                            package_families: [],
                            game_pass: true,
                            game_pass_plans: ['ultimate'],
                            console_only: true,
                          },
                        },
                      ];
                      resolve(true);
                    },
                  });
                });
              case 'open_store_library':
                return undefined;
              case 'xbox_owned_begin':
                return 'XBOX1234';
              case 'xbox_owned_finish':
                return new Promise((resolve) => {
                  Object.assign(window, {
                    approveXboxSignIn() {
                      games = [
                        ...games,
                        {
                          ...game,
                          name: 'Uninstalled purchase',
                          metadata: {
                            ...game.metadata,
                            playtime_seconds: 3720,
                            achievements: [2, 5],
                          },
                          target: {
                            kind: 'xbox_store',
                            product_id: '9NNM7PKZN3JF',
                            package_id: null,
                            package_families: ['purchased_pc'],
                            game_pass: false,
                            account_owned: true,
                          },
                          installed: false,
                          last_launched: null,
                        },
                      ];
                      resolve([1, 0, 'Xbox playtime returned HTTP 403']);
                    },
                  });
                });
              case 'game_launch':
                installRequested = true;
                return {
                  launched: false,
                  dispatched: 'msxbox://game/?productId=9P8LR42PTRGJ',
                };
              default:
                throw new Error(`Unexpected native command: ${name}`);
            }
          },
        },
      });
    },
    {
      game: fixtureGames(1)[0],
      workspace: defaultWorkspace(),
      settings: defaultSettings(),
    },
  );
  await page.goto('/');
  await expect(page.locator('.game-card')).toHaveCount(1);
  await page.getByRole('button', { name: /Game Pass/ }).click();
  await expect(
    page.getByRole('button', { name: 'Refreshing…' }),
  ).toBeDisabled();
  await page.evaluate(() =>
    (window as unknown as { finishCatalog(): void }).finishCatalog(),
  );
  const catalogGame = page.getByRole('button', {
    name: 'Catalog game',
    exact: true,
  });
  await expect(catalogGame).toBeVisible();
  const consoleGame = page.getByRole('button', {
    name: 'Catalog game (Xbox One)',
    exact: true,
  });
  await expect(consoleGame).toHaveCount(0);
  await catalogGame.click();
  await page
    .getByRole('combobox', { name: 'Store copy' })
    .selectOption('xbox-store:ABCD12340001');
  await expect(
    page.getByRole('button', { name: 'Console only', exact: true }),
  ).toBeDisabled();
  await page
    .getByRole('combobox', { name: 'Store copy' })
    .selectOption('xbox-store:9P8LR42PTRGJ');
  await page.getByRole('button', { name: 'Close dialog' }).click();
  await page.getByRole('button', { name: 'Import games' }).click();
  const dialog = page.getByRole('dialog');
  await dialog
    .getByRole('combobox', { name: 'Library', exact: true })
    .selectOption('Game Pass');
  await dialog
    .getByRole('combobox', { name: 'Catalog market' })
    .selectOption('DE');
  await dialog.getByRole('button', { name: 'Import library' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(catalogGame).toHaveCount(1);
  await page
    .getByRole('button', { name: 'Refresh library', exact: true })
    .click();
  await page
    .getByRole('combobox', { name: 'Plan', exact: true })
    .selectOption('essential');
  await expect(catalogGame).toHaveCount(0);
  await page
    .getByRole('combobox', { name: 'Plan', exact: true })
    .selectOption('pc');
  await catalogGame.click();
  await expect(
    page.getByText(/Listed on PC Game Pass, Ultimate/),
  ).toBeVisible();
  await page
    .getByRole('button', { name: 'Install with Xbox', exact: true })
    .click();
  await expect(
    page.getByText('Installation opened in the store'),
  ).toBeVisible();
  await expect(page.getByText(/Checking for installation/)).toBeVisible();
  await page.clock.runFor(16_000);
  await expect(
    page.getByRole('button', { name: 'Install with Xbox' }),
  ).toBeVisible();
  await page.evaluate(() =>
    (window as unknown as { finishInstallation(): void }).finishInstallation(),
  );
  await page.clock.runFor(16_000);
  await expect(page.getByRole('button', { name: 'Play game' })).toBeVisible();
  await expect(page.getByText(/Checking for installation/)).toHaveCount(0);
  await page.getByRole('button', { name: 'Close dialog' }).click();
  await page
    .getByRole('navigation', { name: 'Platforms' })
    .getByRole('button', { name: /\bXbox\b/ })
    .click();
  const filter = page.getByRole('combobox', { name: 'Xbox filter' });
  await expect(catalogGame).toHaveCount(0);
  await filter.selectOption('owned');
  await expect(consoleGame).toHaveCount(0);
  await page
    .getByRole('button', { name: 'Open Microsoft Store library' })
    .click();
  await page.getByRole('button', { name: 'Sync Xbox purchases' }).click();
  await expect(page.getByText('XBOX1234', { exact: true })).toBeVisible();
  await page.evaluate(() =>
    (window as unknown as { approveXboxSignIn(): void }).approveXboxSignIn(),
  );
  await expect(page.getByText('Synced 1 Xbox purchase')).toBeVisible();
  await expect(page.getByText(/Xbox playtime returned HTTP 403/)).toBeVisible();
  await page
    .getByRole('button', { name: 'Uninstalled purchase', exact: true })
    .click();
  await expect(
    page.getByRole('button', { name: 'Install with Xbox' }),
  ).toBeVisible();
  await expect(page.getByText('1h 2m', { exact: true })).toBeVisible();
  await expect(page.getByText('2 / 5', { exact: true })).toBeVisible();
  const calls = await page.evaluate(
    () =>
      (
        window as unknown as {
          storeCalls: { name: string; args: unknown }[];
        }
      ).storeCalls,
  );
  expect(calls.map((call) => call.name)).toEqual(
    expect.arrayContaining([
      'import_epic',
      'import_xbox',
      'import_game_pass',
      'game_launch',
    ]),
  );
  expect(
    calls
      .filter((call) => call.name === 'import_game_pass')
      .map((call) => call.args),
  ).toEqual([
    expect.objectContaining({ marketOverride: null, force: false }),
    expect.objectContaining({ marketOverride: 'DE', force: true }),
    expect.objectContaining({ marketOverride: 'DE', force: true }),
  ]);
  expect(calls.filter((call) => call.name === 'game_launch')).toEqual([
    { name: 'game_launch', args: { handle: 'xbox-store:9P8LR42PTRGJ' } },
  ]);
  expect(calls).toContainEqual({
    name: 'open_store_library',
    args: { store: 'Xbox' },
  });
});

test('automatic metadata continues after an unmatched Epic title without a Steam ID', async ({
  page,
}) => {
  await page.addInitScript(
    ({ base, workspace, settings }) => {
      Object.defineProperty(navigator, 'userAgent', { value: 'Windows' });
      const games = ['Unknown', 'Second'].map((name) => ({
        ...base,
        name,
        cover: null,
        installed: false,
        metadata: { ...base.metadata, description: '', steam_app_id: null },
        target: {
          kind: 'epic',
          app_name: name,
          catalog_namespace: 'games',
          catalog_item_id: name,
        },
      }));
      const jobs: { handle: string; app_id: number | null }[] = [];
      Object.assign(window, {
        jobs,
        __TAURI_INTERNALS__: {
          async invoke(name: string, args: any) {
            switch (name) {
              case 'library_load':
                return structuredClone(games);
              case 'workspace_load':
                return workspace;
              case 'settings_load':
                return settings;
              case 'startup_warnings':
                return [];
              case 'import_epic':
              case 'import_xbox':
                return { warnings: [] };
              case 'import_game_pass':
                return false;
              case 'metadata_fetch': {
                jobs.push(args.input);
                const game = games.find(
                  (g) => 'epic:' + g.name.toLowerCase() === args.input.handle,
                )!;
                if (game.name === 'Unknown')
                  return {
                    game: structuredClone(game),
                    warnings: ['No unique Steam match.'],
                  };
                game.metadata.description = 'Found the second game';
                return { game: structuredClone(game), warnings: [] };
              }
              default:
                throw new Error('Unexpected command ' + name);
            }
          },
        },
      });
    },
    {
      base: fixtureGames(1)[0],
      workspace: defaultWorkspace(),
      settings: defaultSettings(),
    },
  );
  await page.goto('/');
  await expect(page.getByText(/1 game needs review/)).toBeVisible();
  expect(await page.evaluate(() => (window as any).jobs)).toEqual([
    expect.objectContaining({ handle: 'epic:unknown', app_id: null }),
    expect.objectContaining({ handle: 'epic:second', app_id: null }),
  ]);
  await page.getByRole('button', { name: 'Second', exact: true }).click();
  await expect(page.getByText('Found the second game')).toBeVisible();
});

test('only an accepted launch spins the displayed disc and reduced motion skips it', async ({
  page,
}) => {
  const game = fixtureGames(1)[0];
  game.cover = null;
  game.metadata.background = null;
  await page.addInitScript(
    (state) => {
      let request = 0;
      Object.assign(window, {
        __TAURI_INTERNALS__: {
          metadata: { currentWindow: { label: 'main' } },
          transformCallback: () => 1,
          invoke: async (name: string) => {
            if (name === 'game_launch') {
              request++;
              if (request === 1) throw new Error('Launch rejected');
              return { launched: request !== 2 };
            }
            return state[name as keyof typeof state] ?? null;
          },
        },
      });
    },
    {
      library_load: [game],
      workspace_load: defaultWorkspace(),
      settings_load: { ...defaultSettings(), automatic: false },
      startup_warnings: [],
    },
  );
  await page.goto('/');
  const play = page.getByRole('button', { name: 'Play Terraria via PC' });
  const hero = page.locator('.resume .disc');
  const spins = (node: Element) =>
    node.getAnimations().some((animation) => animation.id === 'disc-launch');
  await play.click();
  await expect(page.getByRole('alert')).toContainText('Launch rejected');
  expect(await hero.evaluate(spins)).toBe(false);
  await play.click();
  await expect(page.getByRole('status')).toContainText('Installation opened');
  expect(await hero.evaluate(spins)).toBe(false);
  await play.click();
  await expect.poll(() => hero.evaluate(spins)).toBe(true);
  await expect.poll(() => hero.evaluate(spins)).toBe(false);
  await page.getByRole('button', { name: 'Open details for Terraria' }).click();
  const details = page.getByRole('dialog').locator('.disc');
  await page.getByRole('button', { name: 'Play game', exact: true }).click();
  await expect.poll(() => details.evaluate(spins)).toBe(true);
  expect(await hero.evaluate(spins)).toBe(false);
  await page.keyboard.press('Escape');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await play.click();
  await expect(page.getByRole('status')).toContainText('Launch request sent');
  expect(await hero.evaluate(spins)).toBe(false);
});
