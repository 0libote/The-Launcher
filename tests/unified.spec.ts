import { test, expect } from '@playwright/test';
import { defaultWorkspace, defaultSettings } from '../frontend/lib/model';
import { fixtureGames } from '../frontend/lib/fixtures';

test('Continue playing switches between stores, opens the right game and remembers collapse', async ({
  page,
}) => {
  await page.goto('/?demo');
  const resume = page.getByRole('region', { name: 'Continue playing' });
  await expect(
    resume.getByRole('button', { name: 'Play Terraria via PC' }),
  ).toBeVisible();
  await resume.getByTitle('Feature Portal 2 via Steam').click();
  await resume
    .getByRole('button', { name: 'Open details for Portal 2' })
    .click();
  await expect(
    page.getByRole('dialog').getByRole('heading', { name: 'Portal 2' }),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await resume.getByRole('button', { name: 'Play Portal 2 via Steam' }).click();
  await expect(page.getByRole('alert')).toContainText(
    'Demo games cannot be launched',
  );
  await resume.getByRole('button', { name: 'Continue playing' }).click();
  await page.reload();
  await expect(
    resume.getByRole('button', { name: 'Continue playing' }),
  ).toHaveAttribute('aria-expanded', 'false');
  await page.getByLabel('Search games').fill('Valve');
  await expect(page.locator('.game-card')).toHaveCount(1);
  await expect(resume).toBeHidden();
});

test('saved cross-store filters persist, track library edits, rename and remove without losing games', async ({
  page,
}) => {
  await page.goto('/?demo');
  const filters = page.getByLabel('Library filters', { exact: true });
  const dialog = page.getByRole('dialog');
  await filters.click();
  await dialog.getByLabel('Steam', { exact: true }).check();
  await dialog.getByLabel('PC', { exact: true }).check();
  await dialog
    .getByRole('combobox', { name: 'Tag', exact: true })
    .selectOption('Co-op');
  await dialog
    .getByRole('combobox', { name: 'Availability' })
    .selectOption('installed');
  await dialog.getByLabel('Collection name').fill('Co-op night');
  await dialog.getByText('Save collection', { exact: true }).click();
  await expect(page.locator('.game-card')).toHaveCount(2);
  await page.reload();
  await expect(
    page.getByRole('heading', { name: 'Co-op night' }),
  ).toBeVisible();
  await expect(page.locator('.game-card')).toHaveCount(2);
  const portal = page.getByRole('button', { name: 'Portal 2', exact: true });
  await portal.click({ button: 'right' });
  await page.getByRole('menuitem', { name: 'Edit game' }).click();
  await page.getByLabel('Tags', { exact: true }).fill('Puzzle');
  await page.getByText('Save game', { exact: true }).click();
  await expect(page.locator('.game-card')).toHaveCount(1);
  await expect(portal).toHaveCount(0);
  await filters.click();
  await dialog.getByLabel('Collection name').fill('Local co-op');
  await dialog.getByText('Update collection', { exact: true }).click();
  await page.getByRole('button', { name: /^All games/ }).click();
  await expect(page.locator('.game-card')).toHaveCount(12);
  await page
    .getByRole('navigation', { name: 'Saved collections' })
    .getByText('Local co-op')
    .click();
  await expect(page.locator('.game-card')).toHaveCount(1);
  await filters.click();
  await dialog.getByText('Remove collection', { exact: true }).click();
  await dialog.getByText('Confirm removal', { exact: true }).click();
  await expect(page.locator('.game-card')).toHaveCount(12);
  await expect(
    page.getByRole('navigation', { name: 'Saved collections' }),
  ).toHaveCount(0);
});

test('keyboard menu and preferred copy act on the chosen store and respect filters', async ({
  page,
}) => {
  const [pc, steam, epic] = fixtureGames(3);
  await page.addInitScript(
    (games) =>
      sessionStorage.setItem(
        'launcher-demo',
        JSON.stringify({ schema_version: 1, games }),
      ),
    [pc, { ...steam, installed: false }, { ...epic, name: steam.name }],
  );
  await page.goto('/?demo');
  const card = page.getByRole('button', { name: 'Portal 2', exact: true });
  await card.focus();
  await page.keyboard.press('Shift+F10');
  await expect(page.getByRole('menuitem').first()).toBeFocused();
  await page.getByRole('menuitem', { name: 'Open Steam copy' }).click();
  await page.getByLabel('Prefer this copy on this device').check();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Terraria', exact: true }).click();
  await page.keyboard.press('Escape');
  await page.reload();
  await card.click();
  await expect(page.getByLabel('Store copy')).toHaveValue('steam:620');
  await expect(
    page.getByRole('button', { name: 'Install with Steam' }),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByLabel('Installed', { exact: true }).check();
  await card.click();
  await expect(page.getByLabel('Store copy')).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Play game', exact: true }),
  ).toBeVisible();
});

test('Windows refresh all isolates failures, uses auto-detection and shows fresh counts', async ({
  page,
}) => {
  await page.addInitScript(
    ({ games, workspace, settings }) => {
      Object.defineProperty(navigator, 'userAgent', { value: 'Windows' });
      const calls: { name: string; args: Record<string, unknown> }[] = [];
      Object.assign(window, {
        calls,
        __TAURI_INTERNALS__: {
          async invoke(name: string, args: Record<string, unknown> = {}) {
            calls.push({ name, args });
            switch (name) {
              case 'workspace_load':
                return workspace;
              case 'settings_load':
                return settings;
              case 'library_load':
                return structuredClone(games);
              case 'startup_warnings':
                return [];
              case 'import_steam':
                games[1].installed = true;
                return { warnings: [] };
              case 'import_epic':
                throw new Error('Epic is offline');
              case 'import_installed_store':
              case 'import_xbox':
                return { warnings: [] };
              case 'import_game_pass':
                return false;
              default:
                return null;
            }
          },
        },
      });
    },
    {
      games: fixtureGames(3).map((g) => ({ ...g, installed: false })),
      workspace: defaultWorkspace(),
      settings: { ...defaultSettings(), automatic: false },
    },
  );
  await page.goto('/');
  await page.getByLabel('Refresh game libraries').click();
  const dialog = page.getByRole('dialog');
  await expect(
    dialog.getByText('Epic is offline', { exact: false }),
  ).toBeVisible();
  await page.evaluate(() => {
    (window as any).calls.length = 0;
  });
  await dialog.getByRole('button', { name: 'Refresh all' }).click();
  await expect(dialog.getByText('1 installed', { exact: true })).toBeVisible();
  await expect(
    dialog.getByText('Epic is offline', { exact: false }),
  ).toBeVisible();
  const calls = await page.evaluate(() =>
    (window as any).calls.filter((call: { name: string }) =>
      call.name.startsWith('import_'),
    ),
  );
  expect(calls.map((call: { name: string }) => call.name).sort()).toEqual([
    'import_epic',
    'import_game_pass',
    'import_installed_store',
    'import_installed_store',
    'import_installed_store',
    'import_installed_store',
    'import_steam',
    'import_xbox',
  ]);
  const steam = calls.find(
    (call: { name: string }) => call.name === 'import_steam',
  );
  expect(steam.args.input.api_key).toBeUndefined();
  expect(steam.args.input.account_id).toBeUndefined();
  await page.keyboard.press('Escape');
  await expect(
    page
      .locator('.game-card')
      .filter({ hasText: 'Portal 2' })
      .locator('.installation'),
  ).toHaveText('Installed');
});

test('arrow keys move between the cases and the featured game', async ({
  page,
}) => {
  await page.goto('/?demo');
  await page.locator('.game-card').first().focus();
  await page.keyboard.press('ArrowUp');
  await expect(
    page.getByRole('button', { name: 'Play Terraria via PC' }),
  ).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(
    page.getByRole('button', { name: 'Play Portal 2 via Steam' }),
  ).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(
    page.getByRole('button', { name: 'Portal 2', exact: true }),
  ).toBeFocused();
});
