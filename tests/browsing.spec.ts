import { test, expect } from '@playwright/test';
import { defaultSettings, defaultWorkspace } from '../frontend/lib/model';
import { fixtureGames } from '../frontend/lib/fixtures';

test('resume a sorted platform and a selection past the first page', async ({
  page,
}) => {
  await page.goto('/?demo&count=500');
  await page
    .getByRole('navigation', { name: 'Platforms' })
    .getByText('Steam', { exact: true })
    .click();
  await page.getByLabel('Sort games').selectOption('added');
  await page
    .getByRole('button', { name: /Show more games/ })
    .scrollIntoViewIfNeeded();
  const card = page.locator('.game-card').nth(95);
  await card.click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const scroll = await page.evaluate(() => window.scrollY);
  expect(scroll).toBeGreaterThan(1000);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Steam' })).toBeVisible();
  await expect(page.getByLabel('Sort games')).toHaveValue('added');
  await expect(card).toHaveAttribute('data-selected', 'true');
  await expect
    .poll(() => page.evaluate(() => window.scrollY))
    .toBeCloseTo(scroll, -1);
});

test('choose a store copy and show separate cards', async ({ page }) => {
  const [base] = fixtureGames(1);
  await page.addInitScript(
    (game) =>
      sessionStorage.setItem(
        'launcher-demo',
        JSON.stringify({
          schema_version: 1,
          games: [
            {
              ...game,
              installed: false,
              target: { kind: 'steam', app_id: 10 },
            },
            {
              ...game,
              installed: true,
              target: {
                kind: 'epic',
                app_name: 'one',
                catalog_namespace: '',
                catalog_item_id: '',
              },
            },
          ],
        }),
      ),
    base,
  );
  await page.goto('/?demo');
  await expect(page.locator('.game-card')).toHaveCount(1);
  await page.locator('.game-card').click();
  await expect(page.getByLabel('Store copy')).toHaveValue('epic:one');
  await page.getByLabel('Store copy').selectOption('steam:10');
  await expect(
    page.getByRole('button', { name: 'Install with Steam' }),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByLabel('Show store copies separately').check();
  await expect(page.locator('.game-card')).toHaveCount(2);
});

test('the desktop bounds a saved window to the screen before maximizing', async ({
  page,
}) => {
  await page.addInitScript(
    ({ workspace, settings }) => {
      localStorage.setItem(
        'launcher-window',
        JSON.stringify({ width: 9000, height: 600, maximized: true }),
      );
      const actions: string[] = [];
      Object.assign(window, {
        actions,
        __TAURI_INTERNALS__: {
          metadata: { currentWindow: { label: 'main' } },
          transformCallback: () => 1,
          invoke: async (
            name: string,
            args: { value?: { size?: { width: number; height: number } } },
          ) => {
            if (name === 'plugin:window|set_size')
              actions.push(
                String(args.value?.size?.width),
                String(args.value?.size?.height),
              );
            if (name === 'plugin:window|maximize') actions.push('maximize');
            if (name === 'workspace_load') return workspace;
            if (name === 'settings_load') return settings;
            if (name === 'library_load' || name === 'startup_warnings')
              return [];
            return false;
          },
        },
      });
    },
    { workspace: defaultWorkspace(), settings: defaultSettings() },
  );
  await page.goto('/');
  await expect(
    page.getByRole('heading', { name: 'Your library is empty' }),
  ).toBeVisible();
  const actions = await page.evaluate(
    () => (window as unknown as { actions: string[] }).actions,
  );
  expect(actions).toEqual(['1280', '600', 'maximize']);
});

test('missing and broken covers show the source store across views', async ({
  page,
}) => {
  const [, steam, epic] = fixtureGames(3);
  await page.addInitScript(
    (games) =>
      sessionStorage.setItem(
        'launcher-demo',
        JSON.stringify({ schema_version: 1, games }),
      ),
    [
      { ...steam, cover: null },
      { ...epic, cover: 'https://artwork.invalid/broken.jpg' },
    ],
  );
  await page.route('https://artwork.invalid/**', (route) => route.abort());
  await page.goto('/?demo');
  const steamLogo = page.locator(
    '.game-card .cover [data-store="Steam"] .logo',
  );
  await expect(steamLogo).toBeVisible();
  await expect(steamLogo).not.toHaveCSS('mask-image', 'none');
  await expect(
    page.locator('.game-card .cover [data-store="Epic"]'),
  ).toBeVisible();
  await page.getByRole('button', { name: 'Portal 2', exact: true }).click();
  await expect(
    page.locator('.detail-cover .box .cover [data-store="Steam"]'),
  ).toBeVisible();
  await page.keyboard.press('Escape');
  await page.getByLabel('List view').click();
  await expect(steamLogo).toBeVisible();
});
