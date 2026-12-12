import { expect, test } from 'bun:test';
import { emptyRules, readShelves, shelfGames, type Shelf } from './shelves';
import { fixtureGames } from './fixtures';
import { identity } from './model';
import { groupCopies, representatives } from './browsing';

const shelf: Shelf = {
  name: 'Tonight',
  collection: 'All games',
  sort: 'name',
  query: '',
  installedOnly: false,
  gamePassPlan: 'all',
  xboxFilter: 'all',
  rules: emptyRules(),
};
const [local, steam, epic] = fixtureGames(3);

test('shelves combine platforms, tags, favorites and recorded play without exposing hidden games', () => {
  const games = [local, steam, epic, { ...local, hidden: true }];
  const rules = {
    ...emptyRules(),
    platforms: ['PC', 'Steam'],
    tag: 'Co-op',
    favorite: true,
  };
  expect(shelfGames(games, { ...shelf, rules })).toEqual([steam, local]);
  expect(
    shelfGames(games, { ...shelf, rules: { ...rules, genre: 'Puzzle' } }),
  ).toEqual([steam]);
  const timed = {
    ...steam,
    last_launched: null,
    metadata: { ...steam.metadata, playtime_seconds: 90 },
  };
  const fresh = { ...local, last_launched: null };
  expect(
    shelfGames([timed, fresh], {
      ...shelf,
      rules: { ...rules, history: 'unplayed' },
    }),
  ).toEqual([fresh]);
  expect(
    shelfGames([timed, fresh], {
      ...shelf,
      rules: { ...rules, history: 'played' },
    }),
  ).toEqual([timed]);
});

test('a preferred store wins over the installed default and an explicit choice still wins', () => {
  const pair = [
    { ...steam, installed: false },
    { ...epic, name: steam.name },
  ];
  const groups = groupCopies(pair);
  const preferred = new Set([identity(steam)]);
  expect(representatives(pair, groups, null, 'name', preferred)).toEqual([
    pair[0],
  ]);
  expect(
    representatives(pair, groups, identity(epic), 'name', preferred),
  ).toEqual([pair[1]]);
  const installed = shelfGames(pair, { ...shelf, installedOnly: true });
  expect(
    representatives(installed, groupCopies(installed), null, 'name', preferred),
  ).toEqual([pair[1]]);
});

test('saved filters safely skip bad data and unavailable collections', () => {
  const storage = {
    getItem: () =>
      JSON.stringify([
        null,
        {},
        shelf,
        { ...shelf, collection: 'Game Pass' },
        { ...shelf, rules: null },
      ]),
  } as unknown as Storage;
  expect(readShelves(storage, ['All games'])).toEqual([shelf]);
  expect(
    readShelves({ ...storage, getItem: () => '{bad' }, ['All games']),
  ).toEqual([]);
});
