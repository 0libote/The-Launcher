import { test, expect } from '@playwright/test';
// Physical catalogue records: add/edit/search/details with launch guards.
test('add, search, edit, and remove a physical copy', async ({ page }) => {
  await page.goto('/?demo&count=0');
  await page.getByRole('button', { name: 'Add your first game' }).click();
  await page
    .getByRole('combobox', { name: 'Entry type' })
    .selectOption('physical');
  await page.getByLabel('Game name', { exact: true }).fill('Chrono Trigger');
  await page.getByLabel('Platform', { exact: true }).fill('Super Nintendo');
  await page.getByLabel('Format', { exact: true }).fill('Cartridge');
  await page.getByRole('button', { name: 'Save game' }).click();
  await expect(
    page.getByRole('button', { name: 'Chrono Trigger', exact: true }),
  ).toBeVisible();

  // Search matches platform and format, not just titles.
  await page.getByRole('textbox', { name: 'Search games' }).fill('nintendo');
  await expect(
    page.getByRole('button', { name: 'Chrono Trigger', exact: true }),
  ).toBeVisible();
  await page.getByRole('textbox', { name: 'Search games' }).fill('cartridge');
  await expect(
    page.getByRole('button', { name: 'Chrono Trigger', exact: true }),
  ).toBeVisible();
  await page.getByRole('textbox', { name: 'Search games' }).fill('playstation');
  await expect(
    page.getByRole('button', { name: 'Chrono Trigger', exact: true }),
  ).toHaveCount(0);
  await page.getByRole('textbox', { name: 'Search games' }).fill('');

  // Details show catalogue info and refuse launching.
  await page
    .getByRole('button', { name: 'Chrono Trigger', exact: true })
    .click();
  await expect(
    page.getByRole('dialog').getByText('Super Nintendo', { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('dialog').getByText('Cartridge', { exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole('button', {
      name: 'Physical copy — find it on your shelf',
      exact: true,
    }),
  ).toBeDisabled();

  // Edits keep the same entry while renaming.
  await page.getByRole('button', { name: 'Edit game', exact: true }).click();
  await page
    .getByLabel('Game name', { exact: true })
    .fill('Chrono Trigger (repro)');
  await page.getByLabel('Format', { exact: true }).fill('Boxed');
  await page.getByRole('button', { name: 'Save game' }).click();
  await expect(
    page.getByRole('heading', { name: 'Chrono Trigger (repro)' }),
  ).toBeVisible();
  await expect(
    page.getByRole('dialog').getByText('Boxed', { exact: true }),
  ).toBeVisible();
  await expect(page.locator('.game-card')).toHaveCount(1);

  // Manual entries delete instead of hiding.
  await page
    .getByRole('button', { name: 'Remove from library', exact: true })
    .click();
  await page.getByRole('button', { name: 'Remove game', exact: true }).click();
  await expect(
    page.getByRole('heading', { name: 'Your library is empty' }),
  ).toBeVisible();
});

test('the physical shelf ignores the installed filter and defaults to physical records', async ({
  page,
}) => {
  await page.goto('/?demo');
  await page.getByLabel('Installed', { exact: true }).check();
  await page
    .getByRole('navigation', { name: 'Platforms' })
    .getByText('Physical', { exact: true })
    .click();
  await page.getByRole('button', { name: 'Add game', exact: true }).click();
  await expect(page.getByRole('combobox', { name: 'Entry type' })).toHaveValue(
    'physical',
  );
  await page.getByLabel('Game name', { exact: true }).fill('Retro game');
  await page.getByLabel('Platform', { exact: true }).fill('NES');
  await page.getByLabel('Format', { exact: true }).fill('Cartridge');
  await page.getByRole('button', { name: 'Save game' }).click();
  await expect(page.locator('.game-card')).toHaveCount(1);
  await expect(page.locator('.card-play')).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Physical' })).toBeVisible();
  await expect(page.locator('.game-card')).toHaveCount(1);
});

test('the physical shelf shows discs and cartridges without a launch action', async ({
  page,
}) => {
  await page.goto('/?demo&count=0');
  await page
    .getByRole('navigation', { name: 'Platforms' })
    .getByText('Physical', { exact: true })
    .click();
  for (const format of ['Disc', 'Cartridge']) {
    await page.getByRole('button', { name: 'Add game', exact: true }).click();
    await page.getByLabel('Game name', { exact: true }).fill(format + ' game');
    await page
      .getByLabel('Platform', { exact: true })
      .fill(format === 'Disc' ? 'Xbox 360' : 'Nintendo 64');
    await page.getByLabel('Format', { exact: true }).fill(format);
    await page.getByRole('button', { name: 'Save game', exact: true }).click();
  }
  const shelf = page.getByRole('region', { name: 'On the shelf' });
  await expect(shelf.locator('.cartridge')).toBeVisible();
  await shelf.getByRole('button', { name: 'Next game' }).click();
  await expect(shelf.locator('.disc')).toBeVisible();
  await expect(shelf.getByRole('button', { name: /^Play/ })).toHaveCount(0);
  await shelf
    .getByRole('button', { name: 'Open details for Disc game' })
    .click();
  await expect(page.getByRole('dialog').locator('.disc')).toBeVisible();
});
