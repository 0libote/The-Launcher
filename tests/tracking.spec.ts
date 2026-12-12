import { test, expect } from '@playwright/test';
import { fixtureGames } from '../frontend/lib/fixtures';
import {
  defaultSettings,
  defaultWorkspace,
  type Game,
} from '../frontend/lib/model';

test('manual sessions and progress survive reload and feed filters and sorting', async ({
  page,
}) => {
  await page.goto('/?demo');
  const card = page.getByRole('button', { name: 'Portal 2', exact: true });
  await card.click();
  const dialog = page.getByRole('dialog');
  await dialog
    .getByRole('combobox', { name: 'Progress', exact: true })
    .selectOption('playing');
  await dialog.getByLabel('Log minutes').fill('75');
  await dialog.getByText('Log session', { exact: true }).click();
  await expect(dialog.getByText('1h 15m logged')).toBeVisible();
  await page.reload();
  await page.getByLabel('Sort games').selectOption('playtime');
  await expect(page.locator('.game-card').first()).toContainText('Portal 2');
  await page.getByLabel('Library filters').click();
  await dialog
    .getByRole('combobox', { name: 'Game progress' })
    .selectOption('playing');
  await dialog.getByText('Apply filters').click();
  await expect(page.locator('.game-card')).toHaveCount(1);
  await page.locator('.game-card').click();
  await dialog.getByText('Session history (1)').click();
  await expect(dialog.getByText('Manual', { exact: true })).toBeVisible();
  await dialog
    .getByRole('combobox', { name: 'Progress', exact: true })
    .selectOption('completed');
  await dialog.getByText('Save progress').click();
  await expect(dialog).toHaveCount(0);
  await expect(page.locator('.game-card')).toHaveCount(0);
  await page.getByText('Clear filters').click();
  await page.getByLabel('Sort games').selectOption('name');
  await card.click();
  await expect(
    dialog.getByRole('combobox', { name: 'Progress', exact: true }),
  ).toHaveValue('completed');
  await expect(dialog.getByText('Session history (1)')).toBeVisible();
});

test('Windows imports and groups EA, Battle.net, GOG and Ubisoft, preserving copy-specific tracking and launch handles', async ({
  page,
}) => {
  await page.addInitScript(
    ({ base, workspace, settings }) => {
      Object.defineProperty(navigator, 'userAgent', { value: 'Windows' });
      const games: Game[] = [];
      const launched: string[] = [];
      Object.assign(window, {
        launched,
        __TAURI_INTERNALS__: {
          async invoke(name: string, args: any = {}) {
            switch (name) {
              case 'library_load':
                return structuredClone(games);
              case 'settings_load':
                return settings;
              case 'workspace_load':
                return workspace;
              case 'startup_warnings':
                return [];
              case 'import_epic':
              case 'import_xbox':
                return { warnings: [] };
              case 'import_game_pass':
                return false;
              case 'import_installed_store': {
                const target: Game['target'] =
                  args.store === 'ea'
                    ? { kind: 'ea', id: 'abc', path: 'C:/games/ea.exe' }
                    : args.store === 'battlenet'
                      ? { kind: 'battlenet', id: 'pro' }
                      : args.store === 'gog'
                        ? { kind: 'gog', id: 27, path: 'C:/games/example.exe' }
                        : { kind: 'ubisoft', id: 926 };
                games.push({
                  ...base,
                  cover: null,
                  name: 'Shared title',
                  target,
                  metadata: {
                    ...base.metadata,
                    background: null,
                    logo: null,
                    playtime_seconds: 7200,
                  },
                });
                return { warnings: [] };
              }
              case 'game_launch':
                launched.push(args.handle);
                return { launched: true };
              case 'game_activity': {
                const game = games.find((g) => g.target.kind === 'ubisoft');
                if (!game || args.handle !== 'ubisoft:926')
                  throw new Error('Unexpected store');
                game.metadata.activity = {
                  progress: args.progress,
                  tracked_seconds: args.minutes * 60,
                  launches: 0,
                  sessions: [],
                };
                return null;
              }
              default:
                return null;
            }
          },
        },
      });
    },
    {
      base: fixtureGames(1)[0],
      workspace: defaultWorkspace(),
      settings: { ...defaultSettings(), automatic: false },
    },
  );
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  for (const name of ['GOG', 'Ubisoft Connect', 'EA', 'Battle.net']) {
    await page.getByRole('button', { name: 'Import games' }).click();
    await dialog.getByRole('combobox', { name: 'Library' }).selectOption(name);
    await dialog.getByText('Import library').click();
    await expect(
      page.getByRole('heading', { name, exact: true }),
    ).toBeVisible();
    await expect(page.locator('.game-card')).toHaveCount(1);
  }
  await page.getByRole('button', { name: /^All games/ }).click();
  await expect(page.locator('.game-card')).toHaveCount(1);
  await page.locator('.game-card').click();
  await dialog.getByLabel('Store copy').selectOption('ubisoft:926');
  await dialog.getByLabel('Log minutes').fill('45');
  await dialog.getByText('Log session', { exact: true }).click();
  await expect(dialog.getByText('45 min logged')).toBeVisible();
  await expect(dialog.getByText('2h', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Play game', exact: true }).click();
  await dialog.getByLabel('Store copy').selectOption('gog:27');
  await expect(dialog.getByText('0 min logged')).toBeVisible();
  await dialog.getByRole('button', { name: 'Play game', exact: true }).click();
  for (const handle of ['ea:abc', 'battlenet:pro']) {
    await dialog.getByLabel('Store copy').selectOption(handle);
    await dialog
      .getByRole('button', { name: 'Play game', exact: true })
      .click();
  }
  await expect
    .poll(() => page.evaluate(() => (window as any).launched))
    .toEqual(['ubisoft:926', 'gog:27', 'ea:abc', 'battlenet:pro']);
});
