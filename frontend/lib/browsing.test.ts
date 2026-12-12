import { expect, test } from 'bun:test';
import { fixtureGames } from './fixtures';
import { groupCopies, representatives, refreshSummary } from './browsing';
import { identity, type Game } from './model';

const [base] = fixtureGames(1);
const steam: Game = {
  ...base,
  installed: false,
  target: { kind: 'steam', app_id: 10 },
};
const epic: Game = {
  ...base,
  installed: true,
  target: {
    kind: 'epic',
    app_name: 'one',
    catalog_namespace: '',
    catalog_item_id: '',
  },
};

test('grouped games default to installed and respect a chosen copy', () => {
  const games = [steam, epic, base];
  const groups = groupCopies(games);
  expect(representatives(games, groups, null)).toEqual([epic, base]);
  expect(representatives(games, groups, identity(steam))).toEqual([
    steam,
    base,
  ]);
});

test('conflicting metadata or multiple editions from one store stay separate', () => {
  expect(
    groupCopies([
      steam,
      { ...epic, metadata: { ...epic.metadata, steam_app_id: 11 } },
    ]).size,
  ).toBe(0);
  expect(
    groupCopies([
      steam,
      epic,
      { ...steam, target: { kind: 'steam', app_id: 20 } },
    ]).size,
  ).toBe(0);
});

test('refresh counts only relevant store changes and confirmed install transitions', () => {
  expect(
    refreshSummary([steam], [epic, { ...steam, installed: true }], 'Steam'),
  ).toBe('1 installed');
  expect(refreshSummary([epic], [{ ...epic, installed: null }], 'Epic')).toBe(
    'No library changes',
  );
  expect(refreshSummary([], [epic], 'Epic')).toBe('1 added');
  expect(refreshSummary([epic], [{ ...epic, installed: false }], 'Epic')).toBe(
    '1 no longer installed',
  );
});

test('Game Pass membership and local Xbox installation change independently', () => {
  const target = {
    kind: 'xbox_store' as const,
    product_id: 'ABCD',
    package_id: null,
    package_families: [],
    game_pass: true,
  };
  const listed = { ...base, target, installed: false };
  const installed = {
    ...listed,
    installed: true,
    target: { ...target, package_id: 'example!game' },
  };
  expect(refreshSummary([], [listed], 'Xbox')).toBe('No library changes');
  expect(refreshSummary([], [listed], 'Game Pass')).toBe('1 added');
  expect(refreshSummary([listed], [installed], 'Xbox')).toBe('1 installed');
  expect(refreshSummary([installed], [listed], 'Xbox')).toBe(
    '1 no longer installed',
  );
  expect(refreshSummary([listed], [], 'Game Pass')).toBe('1 left Game Pass');
});

test('Xbox platform variants share one card without merging different editions', () => {
  const product = (name: string, id: string, console_only: boolean): Game => ({
    ...base,
    name,
    installed: false,
    target: {
      kind: 'xbox_store',
      product_id: id,
      package_id: null,
      package_families: [],
      game_pass: true,
      console_only,
    },
  });
  const one = product('Football\u2122 26 Xbox One', 'one', true);
  const series = product('Football 26 Xbox Series X|S', 'series', true);
  const pc = product('Football 26 (PC)', 'pc', false);
  const deluxe = product('Football 26 Deluxe', 'deluxe', false);
  const games = [one, series, pc, deluxe];
  const groups = groupCopies(games);
  expect(representatives(games, groups, null)).toEqual([pc, deluxe]);
  expect(representatives(games, groups, identity(series))).toEqual([
    series,
    deluxe,
  ]);
  expect(
    groupCopies([one, pc, product('Football 26', 'other', false)]).size,
  ).toBe(0);
});
