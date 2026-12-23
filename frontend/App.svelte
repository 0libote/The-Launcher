<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { ContextMenu } from 'bits-ui';
  import StoreIcon from './components/StoreIcon.svelte';
  import Icon from './components/Icon.svelte';
  import Button from './components/ui/button.svelte';
  import GameCase from './components/GameCase.svelte';
  import Cover from './components/Cover.svelte';
  import Modal from './components/Modal.svelte';
  import ShelfFilters from './components/ShelfFilters.svelte';
  import {
    emptyRules,
    labels,
    readPreferences,
    readShelves,
    shelfGames,
    type Shelf,
  } from './lib/shelves';
  import ContinuePlaying from './components/ContinuePlaying.svelte';
  import GameEditor from './components/GameEditor.svelte';
  import GameDetails from './components/GameDetails.svelte';
  import ArtworkChoice from './components/ArtworkChoice.svelte';
  import Preferences from './components/Preferences.svelte';
  import Titlebar from './components/Titlebar.svelte';
  import {
    restoreWindowSize,
    onActivity,
    command,
    demo,
    desktop,
    windowsDesktop,
    demoSnapshot,
    type Snapshot,
  } from './lib/api';
  import {
    groupCopies,
    copyPlatform,
    representatives,
    readBrowsing,
    refreshSummary,
  } from './lib/browsing';
  import { warmThumbnails } from './lib/artwork';
  import {
    defaultWorkspace,
    progressLabels,
    trackedPlaytime,
    type Progress,
    type Activity,
    defaultSettings,
    canFetchMetadata,
    coverFillQueue,
    filterGames,
    gameAction,
    isConsoleOnly,
    type XboxFilter,
    isLaunchable,
    gamePassPlans,
    type GamePassPlan,
    identity,
    source,
    lastPlayed,
    playtime,
    t3LightSkin,
    t3DarkSkin,
    skinPreset,
    isLegacyDefaultSkin,
    type Collection,
    type Game,
    type Library,
    type Sort,
    type View,
    type Workspace,
    type Settings,
  } from './lib/model';
  type Appearance = 'system' | 'light' | 'dark';
  let library = $state.raw<Library>({ schema_version: 1, games: [] });
  let workspace = $state(defaultWorkspace());
  let previewWorkspace = $state<Workspace | null>(null);
  let settings = $state(defaultSettings());
  // Dark-first like Steam/Playnite: game libraries read best on a dark
  // canvas. Users can still pick light or system from Preferences.
  let appearance = $state<Appearance>(
    typeof localStorage !== 'undefined'
      ? (localStorage.getItem('launcher-appearance') as Appearance) || 'dark'
      : 'dark',
  );
  const systemDark = () =>
    typeof window !== 'undefined' &&
    window.matchMedia?.('(prefers-color-scheme: dark)').matches;
  let osDark = $state(systemDark());
  const effectiveAppearance = $derived<Exclude<Appearance, 'system'>>(
    appearance === 'system' ? (osDark ? 'dark' : 'light') : appearance,
  );
  const collections: { name: Collection; icon: string }[] = [
    { name: 'All games', icon: 'library' },
    { name: 'Favorites', icon: 'heart' },
    { name: 'Recently played', icon: 'clock' },
  ];
  const stores: ReturnType<typeof source>[] = [
    'PC',
    'Steam',
    'Epic',
    'Xbox',
    'Physical',
  ];
  if (windowsDesktop)
    stores.push('EA', 'Battle.net', 'GOG', 'Ubisoft Connect', 'Game Pass');
  const browsingStorage = demo ? sessionStorage : localStorage;
  const available: Collection[] = [
    ...collections.map((item) => item.name),
    ...stores,
    'Hidden',
  ];
  const saved = readBrowsing(browsingStorage, available);
  let shelves = $state(readShelves(browsingStorage, available));
  const initialShelf = untrack(() =>
    shelves.find((s) => s.name === saved?.shelf),
  );
  let shelfName = $state(initialShelf?.name ?? '');
  let rules = $state(
    initialShelf ? $state.snapshot(initialShelf.rules) : emptyRules(),
  );
  let preferences = $state(readPreferences(browsingStorage));
  const preferred = $derived(new Set(preferences));
  let separate = $state(saved?.separate ?? false);
  let collection = $state<Collection>(
    initialShelf?.collection ?? saved?.collection ?? 'All games',
  );
  let query = $state(initialShelf?.query ?? '');
  let sort = $state<Sort>(initialShelf?.sort ?? saved?.sort ?? 'name');
  let xboxFilter = $state<XboxFilter>(initialShelf?.xboxFilter ?? 'all');
  let ownershipDate = $state('');
  let installedOnly = $state(
    initialShelf?.installedOnly ?? saved?.installedOnly ?? false,
  );
  const savedPlan = localStorage.getItem('launcher-game-pass-plan');
  let gamePassPlan = $state<GamePassPlan | 'all'>(
    initialShelf?.gamePassPlan ??
      (savedPlan && Object.hasOwn(gamePassPlans, savedPlan)
        ? (savedPlan as GamePassPlan)
        : 'all'),
  );
  let renderLimit = $state(80);
  let loadSentinel = $state<HTMLDivElement>();
  let selectedKey = $state<string | null>(saved?.selectedKey ?? null);
  let detailsOpen = $state(false);
  let viewportWidth = $state(window.innerWidth);
  let mobileNav = $state(false);
  let loading = $state(true);
  let fatal = $state('');
  let status = $state('');
  let error = $state('');
  let pending = $state(0);
  let modal = $state<
    | null
    | 'add'
    | 'edit'
    | 'import'
    | 'sync'
    | 'filters'
    | 'settings'
    | 'metadata'
    | 'artwork'
    | 'remove'
    | 'restore'
  >(null);
  let modalGeneration = 0;
  $effect(() => {
    modal;
    modalGeneration++;
  });
  let dataPath = $state('');
  let importSource = $state('Steam');
  const marketKey = 'launcher-game-pass-market';
  let savedMarket = localStorage.getItem(marketKey) ?? '';
  let gamePassMarket = $state(savedMarket);
  function openImport() {
    gamePassMarket = savedMarket;
    modal = 'import';
    warnings = [];
  }
  let importRoot = $state('');
  let accountId = $state('');
  let apiKey = $state('');
  let sessionArtKey = $state('');
  let metadataQuery = $state('');
  let matches = $state<{ app_id: number; name: string }[]>([]);
  let warnings = $state<string[]>([]);
  let imageChoices = $state<{ label: string; url: string; source: string }[]>(
    [],
  );
  let replaceMetadata = $state(false);
  let imageKind = $state('cover');
  let searchInput: HTMLInputElement;
  let content: HTMLElement;
  let grid = $state<HTMLDivElement | null>(null);
  let menuOpen = $state(false);
  let menuKey = $state('');
  $effect(() => {
    if (menuOpen && !menuGame) menuOpen = false;
  });
  function targetGame(event: MouseEvent | PointerEvent) {
    const card = (event.target as Element)?.closest<HTMLElement>(
      '[data-game-index]',
    );
    const game = card && rendered[Number(card.dataset.gameIndex)];
    menuKey = game ? identity(game) : '';
    if (!game && event.type === 'contextmenu') event.preventDefault();
  }
  function manageGame(game: Game, action: 'edit' | 'artwork' | 'metadata') {
    selectedKey = identity(game);
    if (action === 'metadata') openMetadata();
    else {
      if (action === 'artwork') imageChoices = [];
      modal = action;
    }
  }
  const syncStores = [
    'Steam',
    'Epic',
    'Xbox',
    'EA',
    'Battle.net',
    'GOG',
    'Ubisoft Connect',
    'Game Pass',
  ] as const;
  type Store = (typeof syncStores)[number];
  const syncDescriptions: Record<Store, string> = {
    EA: 'EA games with registered executables',
    'Battle.net': 'Supported Blizzard games installed through Battle.net',
    GOG: 'Registered GOG games with a local executable',
    'Ubisoft Connect': 'Registered Ubisoft Connect installations',
    Steam: 'Installed games in auto-detected Steam folders',
    Epic: 'Local installs and the Epic library cache',
    Xbox: 'Windows installs and cached purchases',
    'Game Pass': 'Subscription catalog for your saved market',
  };

  const activeStore = $derived(
    windowsDesktop &&
      (collection === 'EA' ||
        collection === 'Battle.net' ||
        collection === 'GOG' ||
        collection === 'Ubisoft Connect' ||
        collection === 'Epic' ||
        collection === 'Xbox' ||
        collection === 'Game Pass')
      ? collection
      : null,
  );
  let storeScanning = $state<Record<Store, boolean>>({
    EA: false,
    'Battle.net': false,
    GOG: false,
    'Ubisoft Connect': false,
    Steam: false,
    Epic: false,
    Xbox: false,
    'Game Pass': false,
  });
  let storeMessage = $state<Record<Store, string>>({
    EA: '',
    'Battle.net': '',
    GOG: '',
    'Ubisoft Connect': '',
    Steam: '',
    Epic: '',
    Xbox: '',
    'Game Pass': '',
  });
  const syncBusy = $derived(syncStores.some((store) => storeScanning[store]));
  let syncFailed = $state<Partial<Record<Store, boolean>>>({});
  const syncCounts = $derived(
    syncStores.map((store) => {
      const games = filterGames(library.games, store, '', 'added');
      return {
        store,
        total: games.length,
        installed: games.filter((game) => game.installed).length,
      };
    }),
  );
  let xboxSignInPending = $state(false);
  let xboxSignInCode = $state('');
  let xboxSignInMessage = $state('');
  let xboxSignInGeneration = 0;
  const active = $derived(
    (previewWorkspace ?? workspace).layouts[
      (previewWorkspace ?? workspace).active
    ],
  );
  $effect(() => {
    for (const [key, value] of Object.entries(active.skin))
      document.documentElement.style.setProperty(
        `--${key}`,
        `rgb(${value.join(',')})`,
      );
    document.documentElement.dataset.theme =
      skinPreset(active.skin) ?? effectiveAppearance;
    // Mirrored on <html> (not just .app-shell) so fixed overlays teleported
    // to <body> by the dialog portal still match .has-titlebar rules.
    document.documentElement.classList.toggle('has-titlebar', desktop);
  });
  function applySkin(dark: boolean) {
    active.skin = dark ? t3DarkSkin() : t3LightSkin();
  }
  function setAppearance(next: Appearance) {
    appearance = next;
    try {
      localStorage.setItem('launcher-appearance', next);
    } catch {
      /* Private browsing can block storage; the theme still applies. */
    }
    const dark = next === 'dark' || (next === 'system' && systemDark());
    applySkin(dark);
  }
  function cycleAppearance() {
    setAppearance(
      appearance === 'light'
        ? 'dark'
        : appearance === 'dark'
          ? 'system'
          : 'light',
    );
  }
  const view = $derived(active.layout.view);
  const current = $derived<Shelf>({
    name: shelfName,
    collection,
    query,
    sort,
    installedOnly,
    xboxFilter,
    gamePassPlan,
    rules,
  });
  const ruleLabels = $derived(labels(rules));
  const filtered = $derived(shelfGames(library.games, current));
  const copies = $derived(groupCopies(filtered));
  const visible = $derived(
    separate || !copies.size
      ? filtered
      : representatives(filtered, copies, selectedKey, sort, preferred),
  );
  let collapsed = $state(
    browsingStorage.getItem('launcher-resume-collapsed') === 'true',
  );
  function toggleResume() {
    collapsed = !collapsed;
    try {
      browsingStorage.setItem('launcher-resume-collapsed', String(collapsed));
    } catch {
      error = 'Could not remember the Continue playing setting.';
    }
  }
  const recentGames = $derived(
    collection === 'All games' &&
      !query &&
      !shelfName &&
      !ruleLabels.length &&
      view !== 'list'
      ? visible
          .filter(
            (game) =>
              game.last_launched && game.installed && isLaunchable(game),
          )
          .sort((a, b) => b.last_launched! - a.last_launched!)
          .slice(0, 4)
      : [],
  );
  let showcase = $state<ContinuePlaying>();
  let gameDetails = $state<GameDetails>();
  const featuredGames = $derived(
    recentGames.length
      ? recentGames
      : !query &&
          !shelfName &&
          !ruleLabels.length &&
          view !== 'list' &&
          (collection === 'All games' || collection === 'Physical')
        ? visible.slice(0, 4)
        : [],
  );
  const rendered = $derived(visible.slice(0, renderLimit));
  const menuGame = $derived(
    menuOpen ? rendered.find((game) => identity(game) === menuKey) : undefined,
  );

  $effect(() => {
    collection;
    rules;
    shelfName;
    query;
    sort;
    installedOnly;
    gamePassPlan;
    xboxFilter;
    separate;
    renderLimit = 80;
    if (untrack(() => ready)) window.scrollTo(0, 0);
  });
  $effect(() => {
    const node = loadSentinel;
    if (!node) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) renderLimit += 80;
      },
      { rootMargin: '300px' },
    );
    observer.observe(node);
    return () => observer.disconnect();
  });
  // Decode-ahead: after things settle, warm the next unseen slice so
  // scrolling into it finds art already decoded. Debounced and desktop-only;
  // the warmer itself backs off while visible tiles are loading.
  $effect(() => {
    if (!desktop) return;
    const upcoming = visible.slice(renderLimit, renderLimit + 40);
    if (upcoming.length === 0) return;
    const timer = setTimeout(() => void warmThumbnails(upcoming), 1000);
    return () => clearTimeout(timer);
  });
  const selected = $derived(
    library.games.find((game) => identity(game) === selectedKey) ?? null,
  );
  const visibleSelected = $derived(
    selected && visible.some((game) => identity(game) === selectedKey)
      ? selected
      : null,
  );
  const count = (name: Collection) => {
    const games = filterGames(library.games, name, '', 'added');
    return separate ||
      ![
        'All games',
        'Favorites',
        'Recently played',
        'Hidden',
        'Xbox',
        'Game Pass',
      ].includes(name)
      ? games.length
      : representatives(games, groupCopies(games), null).length;
  };
  const tokens = $derived(
    Object.entries(active.skin)
      .map(([key, rgb]) => `--${key}:rgb(${rgb.join(',')})`)
      .join(';'),
  );
  const coverUrl = (_game: Game) => null;
  function adoptLibrary(next: Library) {
    const target = selected?.target;
    if (target?.kind === 'xbox') {
      const match = next.games.find(
        (game) =>
          game.target.kind === 'xbox_store' &&
          game.target.package_id?.toLowerCase() ===
            target.package_id.toLowerCase(),
      );
      if (match) selectedKey = identity(match);
    }
    if (
      target?.kind === 'game_pass' &&
      !next.games.some((game) => identity(game) === selectedKey)
    ) {
      const match = next.games.find(
        (game) =>
          game.target.kind === 'xbox_store' &&
          game.target.product_id.toUpperCase() ===
            target.product_id.toUpperCase(),
      );
      if (match) selectedKey = identity(match);
    }
    library = next;
  }

  function adopt(snapshot: Snapshot, updateLibrary = true) {
    // Only replace exact matches for retired presets.
    const dark = effectiveAppearance === 'dark';
    for (const layout of snapshot.workspace.layouts) {
      if (isLegacyDefaultSkin(layout.skin))
        layout.skin = dark ? t3DarkSkin() : t3LightSkin();
    }
    if (updateLibrary) adoptLibrary(snapshot.library);
    workspace = snapshot.workspace;
    if (skinPreset(active.skin)) applySkin(dark);
    settings = snapshot.settings;
    dataPath = snapshot.data_path;
    const nav = workspace.layouts[workspace.active]?.layout.navigation;
    if (nav === 'left' || nav === 'right') prevNav = nav;
    if (snapshot.warnings?.length) warnings = snapshot.warnings;
  }
  let reloadGeneration = 0;
  let appliedLibraryGeneration = 0;
  let libraryGeneration = 0;
  async function reload() {
    const generation = ++reloadGeneration;
    const libraryRequest = ++libraryGeneration;
    const snapshot = await command<Snapshot>('get_snapshot');
    if (generation === reloadGeneration) {
      const updateLibrary = libraryRequest > appliedLibraryGeneration;
      adopt(snapshot, updateLibrary);
      if (updateLibrary) appliedLibraryGeneration = libraryRequest;
    }
  }
  async function reloadLibrary() {
    const generation = ++libraryGeneration;
    const next = await command<Library>('get_library');
    if (generation > appliedLibraryGeneration) {
      adoptLibrary(next);
      appliedLibraryGeneration = generation;
    }
  }
  async function refreshCatalog(force: boolean, market: string) {
    if (await command<boolean>('refresh_game_pass', { force, market }))
      await reloadLibrary();
  }
  let xboxProductsChecked = false;
  const attemptedMetadata = new Set<string>();
  function fillStoreGames(
    store: Exclude<Store, 'Steam' | 'Game Pass'>,
    force: boolean,
  ) {
    if (!settings.automatic || !settings.download_text) return;
    const games = library.games.filter((game) => {
      if (
        source(game) !== store ||
        game.hidden ||
        game.metadata.description ||
        (game.target.kind === 'xbox_store' &&
          !game.target.account_owned &&
          !game.target.package_id)
      )
        return false;
      const key = identity(game);
      if (!force && attemptedMetadata.has(key)) return false;
      if (!force && !game.metadata.steam_app_id) {
        const missed = localStorage.getItem('launcher-unmatched:' + key);
        if (missed) {
          const [at, ...title] = missed.split(' ');
          if (
            title.join(' ') === game.name &&
            Date.now() - Number(at) < 86400000
          )
            return false;
        }
      }
      attemptedMetadata.add(key);
      return true;
    });
    if (games.length) void automaticMetadata(games);
  }
  async function refreshStore(store: Store, force = false) {
    if (storeScanning[store]) return;
    storeScanning[store] = true;
    syncFailed[store] = false;
    const before = library.games;
    try {
      if (store === 'Game Pass') {
        await refreshCatalog(force, savedMarket);
        storeMessage[store] = refreshSummary(before, library.games, store);
      } else {
        const result = await command<{
          warnings: string[];
          ownership_updated_ms?: number;
        }>('import_games', {
          source: store.toLowerCase(),
          resolveProducts: force || !xboxProductsChecked,
        });
        if (store === 'Xbox') {
          xboxProductsChecked = true;
          if (result.ownership_updated_ms)
            ownershipDate = new Date(
              result.ownership_updated_ms,
            ).toLocaleDateString(undefined, {
              day: 'numeric',
              month: 'short',
              year: 'numeric',
            });
        }
        await reloadLibrary();
        if (store === 'Steam') {
          if (settings.automatic)
            void automaticMetadata(
              library.games.filter((game) => game.target.kind === 'steam'),
            );
        } else fillStoreGames(store, force);
        storeMessage[store] = [
          refreshSummary(before, library.games, store),
          result.warnings[0],
        ]
          .filter(Boolean)
          .join(' · ');
      }
    } catch (e) {
      syncFailed[store] = true;
      storeMessage[store] = e instanceof Error ? e.message : String(e);
    } finally {
      storeScanning[store] = false;
    }
  }
  async function syncXboxPurchases() {
    const attempt = ++xboxSignInGeneration;
    xboxSignInPending = true;
    xboxSignInMessage = 'Opening Microsoft sign-in…';
    try {
      const code = await command<string>('xbox_owned_begin');
      xboxSignInCode = code;
      xboxSignInMessage = '';
      const before = library.games;
      const [count, times, warning] = await command<[number, number, string]>(
        'xbox_owned_finish',
        { code },
      );
      if (attempt !== xboxSignInGeneration) return;
      await reloadLibrary();
      fillStoreGames('Xbox', false);
      xboxSignInMessage = `Synced ${count} Xbox ${count === 1 ? 'purchase' : 'purchases'} · ${refreshSummary(before, library.games, 'Xbox')} · ${times ? 'Playtime synced for ' + times + (times === 1 ? ' game' : ' games') : warning || 'No matching Xbox titles'}${times && warning ? ' · ' + warning : ''}`;
    } catch (error) {
      if (attempt === xboxSignInGeneration) xboxSignInMessage = String(error);
    } finally {
      if (attempt === xboxSignInGeneration) {
        xboxSignInCode = '';
        xboxSignInPending = false;
      }
    }
  }
  async function cancelXboxSignIn() {
    ++xboxSignInGeneration;
    xboxSignInCode = '';
    try {
      await command('xbox_owned_cancel');
      xboxSignInMessage = 'Xbox sign-in cancelled';
    } catch (error) {
      xboxSignInMessage = String(error);
    } finally {
      xboxSignInPending = false;
    }
  }
  const installChecks = $state<
    Record<string, { store: 'Epic' | 'Xbox'; until: number }>
  >({});
  let installTimer: ReturnType<typeof setTimeout> | undefined;

  function scheduleInstallCheck() {
    if (installTimer !== undefined || !Object.keys(installChecks).length)
      return;
    installTimer = setTimeout(checkInstallations, 15_000);
  }

  async function checkInstallations() {
    const stores = new Set<'Epic' | 'Xbox'>();
    for (const [key, check] of Object.entries(installChecks)) {
      const game = library.games.find(
        (entry) =>
          identity(entry) === key ||
          (entry.target.kind === 'xbox_store' &&
            entry.target.package_id &&
            `xbox:${entry.target.package_id.toLowerCase()}` === key),
      );
      if (!game || game.installed === true || Date.now() >= check.until)
        delete installChecks[key];
      else stores.add(check.store);
    }
    if (!document.hidden)
      await Promise.all([...stores].map((store) => refreshStore(store)));
    installTimer = undefined;
    scheduleInstallCheck();
  }

  let lastFocusedScan = 0;
  function scanOnFocus() {
    if (loading || fatal || Date.now() - lastFocusedScan < 5000) return;
    if (
      lastFocusedScan &&
      library.games.some((game) => game.target.kind === 'steam')
    ) {
      void command<boolean>('steam_activity_refresh')
        .then((changed) => (changed ? reloadLibrary() : undefined))
        .catch((e) => (error = String(e)));
    }
    lastFocusedScan = Date.now();
    void refreshStore('Epic');
    void refreshStore('Xbox');
  }
  async function task(fn: () => Promise<void>, message = '') {
    error = '';
    pending++;
    try {
      await fn();
      if (message) status = message;
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    } finally {
      pending--;
    }
  }
  function persistDemo() {
    if (demo)
      sessionStorage.setItem(
        'launcher-demo',
        JSON.stringify($state.snapshot(library)),
      );
  }
  async function saveGame(game: Game) {
    if (demo) {
      const old = modal === 'edit' ? selectedKey : null;
      if (
        library.games.some(
          (entry) =>
            identity(entry) === identity(game) && identity(entry) !== old,
        )
      )
        throw new Error('This game is already in your library.');
      library = {
        ...library,
        games: old
          ? library.games.map((entry) =>
              identity(entry) === old ? game : entry,
            )
          : [...library.games, game],
      };
      persistDemo();
    } else {
      game = await command<Game>('save_game', {
        game: $state.snapshot(game),
        original: modal === 'edit' ? $state.snapshot(selected?.target) : null,
      });
      await reload();
    }
    selectedKey = identity(game);
    status = 'Game saved';
    if (settings.automatic && !demo) void task(() => automaticMetadata([game]));
  }
  async function updateGame(game: Game, patch: Partial<Game>) {
    if (demo) {
      library = {
        ...library,
        games: library.games.map((entry) =>
          identity(entry) === identity(game) ? { ...entry, ...patch } : entry,
        ),
      };
      persistDemo();
    } else {
      await command('update_game', {
        target: $state.snapshot(game.target),
        patch,
      });
      await reload();
    }
  }
  async function saveActivity(
    game: Game,
    progress: Progress,
    minutes: number | null,
  ) {
    if (demo) {
      const now = Math.floor(Date.now() / 1000);
      const previous = game.metadata.activity;
      const activity: Activity = {
        progress,
        launches: previous?.launches ?? 0,
        tracked_seconds: (previous?.tracked_seconds ?? 0) + (minutes ?? 0) * 60,
        sessions: [...(previous?.sessions ?? [])],
      };
      if (minutes) {
        activity.sessions.unshift({
          started_at: now - minutes * 60,
          seconds: minutes * 60,
          origin: 'manual',
        });
        activity.sessions = activity.sessions.slice(0, 30);
      }
      await updateGame(game, {
        metadata: { ...game.metadata, activity },
        last_launched: minutes ? now : game.last_launched,
      });
    } else {
      await command('game_activity', {
        target: $state.snapshot(game.target),
        progress,
        minutes,
      });
      await reloadLibrary();
    }
    if (!visibleSelected) detailsOpen = false;
  }
  function rememberCopies(game: Game, enabled: boolean) {
    const group = new Set(copies.get(game)?.map(identity));
    const next = preferences.filter((key) => !group.has(key));
    if (enabled) next.push(identity(game));
    try {
      browsingStorage.setItem(
        'launcher-preferred-copies',
        JSON.stringify(next),
      );
      preferences = next;
    } catch {
      error = 'Could not save the preferred copy.';
    }
  }
  function openShelf(shelf: Shelf) {
    collection = shelf.collection;
    rules = $state.snapshot(shelf.rules);
    shelfName = shelf.name;
    query = shelf.query;
    sort = shelf.sort;
    installedOnly = shelf.installedOnly;
    xboxFilter = shelf.xboxFilter;
    gamePassPlan = shelf.gamePassPlan;
    mobileNav = false;
    detailsOpen = false;
    modal = null;
  }
  function saveShelves(next: Shelf[]) {
    try {
      browsingStorage.setItem('launcher-shelves', JSON.stringify(next));
      shelves = next;
      return true;
    } catch {
      error = 'Could not save collections on this device.';
      return false;
    }
  }
  function applyShelf(draft: Shelf, save: boolean) {
    if (save) {
      const next = shelfName
        ? shelves.map((s) => (s.name === shelfName ? draft : s))
        : [...shelves, draft];
      if (!saveShelves(next)) {
        modal = null;
        return;
      }
    }
    openShelf({ ...draft, name: save ? draft.name : shelfName });
  }
  function resetFilters() {
    query = '';
    installedOnly = false;
    xboxFilter = 'all';
    gamePassPlan = 'all';
    rules = emptyRules();
    shelfName = '';
    detailsOpen = false;
  }
  function chooseCollection(name: Collection) {
    if (shelfName || ruleLabels.length) resetFilters();
    rules = emptyRules();
    collection = name;
    mobileNav = false;
    detailsOpen = false;
  }
  function chooseGame(game: Game) {
    selectedKey = identity(game);
    detailsOpen = true;
  }
  async function play(game: Game) {
    if (!isLaunchable(game)) return;
    await task(async () => {
      if (demo)
        throw new Error(
          'Demo games cannot be launched. Add your own games in the desktop app.',
        );
      const result = await command<{ launched: boolean }>('launch_game', {
        target: $state.snapshot(game.target),
      });
      if (result.launched) {
        if (detailsOpen) gameDetails?.spin(game);
        else showcase?.spin(game);
        await reloadLibrary();
      } else if (windowsDesktop) {
        const kind = game.target.kind;
        if (kind === 'epic' || kind === 'xbox' || kind === 'xbox_store') {
          installChecks[identity(game)] = {
            store: kind === 'epic' ? 'Epic' : 'Xbox',
            until: Date.now() + 2 * 60 * 60 * 1000,
          };
          scheduleInstallCheck();
        }
      }
      status = result.launched
        ? 'Launch request sent'
        : 'Installation opened in the store';
    });
  }
  async function pick(kind: string) {
    return command<string | null>('pick_path', { kind });
  }
  async function setView(next: View) {
    const before = $state.snapshot(workspace);
    active.layout.view = next;
    if (!demo)
      await task(async () => {
        try {
          await command('save_workspace', {
            workspace: $state.snapshot(workspace),
          });
        } catch (e) {
          workspace = before;
          throw e;
        }
      });
  }
  async function persistWorkspace(before: Workspace) {
    if (demo) return;
    await task(async () => {
      try {
        await command('save_workspace', {
          workspace: $state.snapshot(workspace),
        });
      } catch (e) {
        workspace = before;
        throw e;
      }
    });
  }
  let expanded = $state(false);
  const compactRail = $derived(
    viewportWidth > 600 && !expanded && active.layout.navigation !== 'hidden',
  );
  let prevNav = $state<'left' | 'right'>('left');
  async function toggleNav() {
    if (
      typeof window !== 'undefined' &&
      window.matchMedia?.('(max-width: 600px)').matches
    ) {
      mobileNav = !mobileNav;
      return;
    }
    if (active.layout.navigation !== 'hidden') {
      expanded = !expanded;
      return;
    }
    const before = $state.snapshot(workspace);
    active.layout.navigation = prevNav;
    mobileNav = false;
    await persistWorkspace(before);
  }
  function setTileWidth(width: number) {
    active.layout.tile_width = Math.min(320, Math.max(130, Math.round(width)));
  }
  async function saveTileWidth() {
    await persistWorkspace($state.snapshot(workspace));
  }
  async function importGames() {
    const generation = modalGeneration;
    await task(async () => {
      if (demo)
        throw new Error('Open the desktop app to scan your installed games.');
      const before = library.games;
      const store = importSource;
      if (store === 'Game Pass') {
        if (storeScanning[store]) return;
        const market = gamePassMarket;
        storeScanning[store] = true;
        try {
          await refreshCatalog(true, market);
          savedMarket = market;
          localStorage.setItem(marketKey, market);
          storeMessage[store] = refreshSummary(before, library.games, store);
          status = store + ' - ' + storeMessage[store];
          apiKey = '';
          if (modal === 'import' && generation === modalGeneration) {
            modal = null;
            chooseCollection(store);
          }
        } finally {
          storeScanning[store] = false;
        }
        return;
      }
      const result = await command<{ warnings: string[] }>('import_games', {
        source: store.toLowerCase(),
        root: importRoot || null,
        accountId: accountId || null,
        apiKey: apiKey || null,
      });
      warnings = result.warnings;
      if (
        (store === 'EA' ||
          store === 'Battle.net' ||
          store === 'GOG' ||
          store === 'Ubisoft Connect') &&
        modal === 'import' &&
        generation === modalGeneration
      )
        chooseCollection(store);
      apiKey = '';
      await reload();
      if (modal === 'import' && generation === modalGeneration) modal = null;
      const summary = refreshSummary(before, library.games, store);
      if (settings.automatic)
        void automaticMetadata(
          library.games.filter((game) => source(game) === store),
        );
      status = store + ' · ' + summary;
    });
  }
  let stopMetadata = false;
  let metadataRunning = $state(false);
  const notice = $derived(
    error || (pending > 0 && !metadataRunning ? 'Working…' : status),
  );
  $effect(() => {
    if (!status || error || pending || metadataRunning || modal) return;
    const timer = setTimeout(() => (status = ''), 6000);
    return () => clearTimeout(timer);
  });
  const metadataQueue: { key: string; coversOnly: boolean }[] = [];
  async function automaticMetadata(games: Game[], onlyCovers = false) {
    const queued = new Set(
      metadataQueue
        .filter((job) => job.coversOnly === onlyCovers)
        .map((job) => job.key),
    );
    const eligible = onlyCovers
      ? coverFillQueue(games, queued)
      : games.filter(
          (game) =>
            !game.hidden &&
            !queued.has(identity(game)) &&
            canFetchMetadata(game) &&
            (game.target.kind !== 'xbox_store' ||
              game.target.account_owned ||
              game.target.package_id ||
              game.metadata.steam_app_id),
        );
    for (const game of eligible)
      metadataQueue.push({ key: identity(game), coversOnly: onlyCovers });
    if (metadataRunning) return;
    if (!metadataQueue.length) {
      if (onlyCovers) status = 'No missing covers to fill';
      return;
    }
    let filled = 0;
    let skipped = 0;
    metadataRunning = true;
    stopMetadata = false;
    try {
      while (metadataQueue.length && !stopMetadata) {
        const { key, coversOnly } = metadataQueue.shift()!;
        const game = library.games.find((entry) => identity(entry) === key);
        if (!game || game.hidden || (coversOnly && game.cover != null))
          continue;
        status = `${coversOnly ? 'Filling cover' : 'Fetching metadata'} for ${game.name}… (${metadataQueue.length} remaining)`;
        try {
          const result = await command<{ game: Game; warnings: string[] }>(
            'fetch_metadata',
            {
              target: $state.snapshot(game.target),
              replace: false,
              coversOnly,
              key: sessionArtKey,
              linkedId: game.metadata.steam_app_id,
              provider: settings.artwork_provider,
            },
          );
          if (coversOnly && result.game?.cover) filled++;
          warnings = [
            ...warnings,
            ...(result.warnings ?? []).map(
              (warning) => game.name + ' · ' + warning,
            ),
          ];
          const index = library.games.indexOf(game);
          if (index >= 0 && result.game && identity(result.game) === key) {
            const games = library.games.slice();
            games[index] = result.game;
            library = { ...library, games };
          } else await reloadLibrary();
          if (
            result.warnings?.some((warning) =>
              warning.includes('No unique Steam match'),
            )
          ) {
            skipped++;
            if (['Epic', 'Xbox'].includes(source(game)))
              localStorage.setItem(
                'launcher-unmatched:' + key,
                Date.now() + ' ' + game.name,
              );
          }
          if (
            result.warnings?.some((warning) =>
              /429|rate limit|could not be reached|timeout/i.test(warning),
            )
          )
            stopMetadata = true;
        } catch (e) {
          warnings = [...warnings, game.name + ' - ' + String(e)];
          skipped++;
          if (/429|rate limit|could not be reached|timeout/i.test(String(e)))
            stopMetadata = true;
        }
        if (metadataQueue.length && !stopMetadata)
          await new Promise((resolve) => setTimeout(resolve, 500));
      }
      status = stopMetadata
        ? 'Metadata fetching stopped'
        : onlyCovers
          ? `Filled ${filled} missing ${filled === 1 ? 'cover' : 'covers'}`
          : skipped
            ? 'Metadata finished. ' +
              skipped +
              (skipped === 1 ? ' game needs review.' : ' games need review.')
            : 'Metadata updated';
    } finally {
      metadataRunning = false;
      metadataQueue.length = 0;
    }
  }
  function openMetadata() {
    if (!selected) return;
    metadataQuery = selected.name;
    matches = [];
    replaceMetadata = false;
    modal = 'metadata';
  }
  async function findMetadata() {
    const q = metadataQuery;
    const generation = modalGeneration;
    await task(async () => {
      const results = await command<typeof matches>('search_metadata', {
        query: q,
      });
      if (
        metadataQuery === q &&
        modal === 'metadata' &&
        generation === modalGeneration
      )
        matches = results;
    });
  }
  async function fetchMetadata(id?: number) {
    const generation = modalGeneration;
    const game = selected;
    if (!game) return;
    await task(async () => {
      const result = await command<{ warnings: string[] }>('fetch_metadata', {
        target: $state.snapshot(game.target),
        appId: id ?? null,
        replace: replaceMetadata,
        key: sessionArtKey,
        linkedId: game.metadata.steam_app_id,
        provider: settings.artwork_provider,
      });
      warnings = result.warnings ?? [];
      await reload();
      if (modal === 'metadata' && generation === modalGeneration) modal = null;
    }, 'Metadata updated');
  }
  async function chooseLocalCover() {
    if (!selected) return;
    const game = selected;
    await task(async () => {
      await command('choose_cover', { target: $state.snapshot(game.target) });
      await reload();
    });
  }
  async function browseArtwork() {
    const generation = modalGeneration;
    const kind = imageKind;
    const game = selected;
    if (!game) return;
    await task(async () => {
      const choices = await command<typeof imageChoices>('artwork_choices', {
        target: $state.snapshot(game.target),
        kind,
        key: sessionArtKey,
        linkedId: game.metadata.steam_app_id,
        provider: settings.artwork_provider,
      });
      if (
        selectedKey === identity(game) &&
        modal === 'artwork' &&
        generation === modalGeneration &&
        kind === imageKind
      )
        imageChoices = choices;
    });
  }
  async function useArtwork(choice: {
    label: string;
    url: string;
    source: string;
  }) {
    if (!selected) return;
    const game = selected;
    const generation = modalGeneration;
    await task(async () => {
      await command('set_artwork', {
        target: $state.snapshot(game.target),
        kind: imageKind,
        choice,
      });
      await reload();
      if (modal === 'artwork' && generation === modalGeneration) modal = null;
    }, 'Artwork updated');
  }
  async function cleanArtworkCache() {
    const report = await command<{ removed: number; errors: string[] }>(
      'clean_artwork_cache',
    );
    if (report.errors.length) warnings = [...warnings, ...report.errors];
    return (
      `Removed ${report.removed} unused artwork ${report.removed === 1 ? 'file' : 'files'}` +
      (report.errors.length
        ? ' · Some files could not be checked or removed. See library warnings.'
        : '')
    );
  }
  async function removeGame() {
    const generation = modalGeneration;
    if (!selected) return;
    const game = selected;
    await task(async () => {
      if (demo) {
        library = {
          ...library,
          games: library.games.filter(
            (entry) => identity(entry) !== identity(game),
          ),
        };
        persistDemo();
      } else {
        await command('remove_game', { target: $state.snapshot(game.target) });
        await reload();
      }
      if (selectedKey === identity(game)) {
        selectedKey = null;
        detailsOpen = false;
      }
      if (modal === 'remove' && generation === modalGeneration) modal = null;
    }, 'Game removed from library');
  }
  function clearSearch() {
    query = '';
    searchInput.focus();
  }
  async function focusGame(game: Game) {
    renderLimit = Math.max(renderLimit, visible.indexOf(game) + 1);
    selectedKey = identity(game);
    await tick();
    const card = grid?.querySelector<HTMLElement>('[data-selected="true"]');
    card?.focus({ preventScroll: true });
    card?.scrollIntoView({ block: 'nearest' });
  }
  function keyboard(event: KeyboardEvent) {
    if (
      event.isComposing ||
      event.defaultPrevented ||
      menuOpen ||
      (event.target as Element)?.closest?.('[role="menu"]')
    )
      return;
    if (
      event.key === 'F10' &&
      event.shiftKey &&
      (event.target as Element)?.matches?.('.game-card')
    ) {
      event.preventDefault();
      const card = event.target as HTMLElement;
      const rect = card.getBoundingClientRect();
      card.dispatchEvent(
        new MouseEvent('contextmenu', {
          bubbles: true,
          cancelable: true,
          clientX: rect.left + 20,
          clientY: Math.max(100, rect.top + 20),
        }),
      );
      void tick().then(() =>
        document
          .querySelector<HTMLElement>(
            '.game-menu [role="menuitem"]:not([aria-disabled="true"])',
          )
          ?.focus(),
      );
      return;
    }
    if (event.target === searchInput && !modal) {
      if (event.key === 'Escape' && query) {
        event.preventDefault();
        clearSearch();
        return;
      }
      if (
        visible.length &&
        (event.key === 'ArrowDown' || event.key === 'Enter')
      ) {
        event.preventDefault();
        if (event.key === 'Enter') chooseGame(visible[0]);
        else void focusGame(visible[0]);
        return;
      }
    }
    if (event.key === 'Escape') {
      if (!modal) {
        detailsOpen = false;
        mobileNav = false;
      }
      return;
    }
    if (
      modal ||
      (detailsOpen && visibleSelected && active.layout.details !== 'right')
    )
      return;
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      searchInput?.focus();
      searchInput?.select();
      return;
    }
    if (
      event.key.toLowerCase() === 'a' &&
      event.altKey &&
      (event.ctrlKey || event.metaKey)
    ) {
      event.preventDefault();
      cycleAppearance();
      return;
    }
    const target = event.target as HTMLElement;
    const tag = target?.tagName;
    if (
      event.key === '/' &&
      !event.ctrlKey &&
      !event.metaKey &&
      tag !== 'INPUT' &&
      tag !== 'TEXTAREA' &&
      tag !== 'SELECT'
    ) {
      event.preventDefault();
      searchInput?.focus();
      searchInput?.select();
      return;
    }
    if (
      !visible.length ||
      (target &&
        ['INPUT', 'TEXTAREA', 'SELECT', 'BUTTON'].includes(target.tagName) &&
        !target.closest('.game-card'))
    )
      return;
    if (
      ['ArrowRight', 'ArrowLeft', 'ArrowDown', 'ArrowUp'].includes(event.key)
    ) {
      event.preventDefault();
      const columns =
        view === 'list'
          ? 1
          : Math.max(
              1,
              (grid ? getComputedStyle(grid).gridTemplateColumns : '1')
                .toString()
                .split(' ').length,
            );
      const index = Math.max(
        0,
        visible.findIndex((game) => identity(game) === selectedKey),
      );
      if (
        event.key === 'ArrowUp' &&
        index < columns &&
        showcase &&
        !collapsed
      ) {
        showcase.move(0);
        return;
      }
      const step =
        event.key === 'ArrowRight'
          ? 1
          : event.key === 'ArrowLeft'
            ? -1
            : event.key === 'ArrowDown'
              ? columns
              : -columns;
      const next =
        visible[
          Math.min(
            visible.length - 1,
            Math.max(0, visibleSelected ? index + step : 0),
          )
        ];
      void focusGame(next);
    }
  }
  let ready = $state(false);
  function rememberBrowsing() {
    if (!ready || fatal || (!desktop && !demo)) return;
    try {
      browsingStorage.setItem(
        'launcher-browsing',
        JSON.stringify({
          collection,
          shelf: shelfName,
          sort,
          installedOnly,
          separate,
          selectedKey,
          scroll: query ? 0 : window.scrollY,
          limit: query ? 80 : renderLimit,
        }),
      );
    } catch {
      // Browsing still works when preference storage is full.
    }
  }
  $effect(() => {
    rememberBrowsing();
  });
  onMount(() => {
    (async () => {
      try {
        if (demo) adopt(demoSnapshot());
        else if (desktop) await Promise.all([reload(), restoreWindowSize()]);
        else adopt({ library, workspace, settings, data_path: '' });
      } catch (e) {
        fatal = String(e);
      } finally {
        await tick();
        if (saved)
          renderLimit = Math.max(80, Math.min(saved.limit, visible.length));
        if (!visibleSelected) selectedKey = null;
        loading = false;
        await tick();
        if (saved) window.scrollTo(0, saved.scroll);
        ready = true;
      }
      if (windowsDesktop && !fatal) {
        scanOnFocus();
        void refreshStore('Game Pass');
      }
    })();
    const media = window.matchMedia?.('(prefers-color-scheme: dark)');
    const onSystemTheme = () => {
      osDark = systemDark();
      if (appearance !== 'system') return;
      if (!skinPreset(active.skin)) return;
      applySkin(systemDark());
    };
    media?.addEventListener?.('change', onSystemTheme);
    // Poll only while a controller is attached; keyboard/mouse work without this timer.
    let frame = 0;
    let lastAction = 0;
    let wasConfirm = false;
    let wasBack = false;
    let shoulder = 0;
    const controller = (time: number) => {
      const pad = navigator.getGamepads?.().find((pad) => pad?.connected);
      if (pad) {
        const direction = pad.buttons[5]?.pressed
          ? 1
          : pad.buttons[4]?.pressed
            ? -1
            : 0;
        const focused = document.activeElement;
        const inShowcase =
          !collapsed &&
          focused instanceof HTMLButtonElement &&
          focused.closest('.resume');
        if (
          direction &&
          direction !== shoulder &&
          !modal &&
          !detailsOpen &&
          !collapsed
        )
          showcase?.move(direction);
        shoulder = direction;
        const confirm = pad.buttons[0]?.pressed;
        if (confirm && !wasConfirm && !modal) {
          if (detailsOpen && visibleSelected) void play(visibleSelected);
          else if (inShowcase) focused.click();
          else if (visibleSelected) detailsOpen = true;
          else if (visible[0]) chooseGame(visible[0]);
        }
        wasConfirm = confirm;
        const back = pad.buttons[1]?.pressed;
        if (back && !wasBack) {
          if (modal) {
            modal = null;
            previewWorkspace = null;
            apiKey = '';
          } else detailsOpen = false;
        }
        wasBack = back;
        if (time - lastAction > 180 && !detailsOpen && !modal) {
          const key =
            pad.buttons[15]?.pressed || pad.axes[0] > 0.5
              ? 'ArrowRight'
              : pad.buttons[14]?.pressed || pad.axes[0] < -0.5
                ? 'ArrowLeft'
                : pad.buttons[13]?.pressed || pad.axes[1] > 0.5
                  ? 'ArrowDown'
                  : pad.buttons[12]?.pressed || pad.axes[1] < -0.5
                    ? 'ArrowUp'
                    : '';
          if (key) {
            if (inShowcase)
              focused.dispatchEvent(
                new KeyboardEvent('keydown', {
                  key,
                  bubbles: true,
                  cancelable: true,
                }),
              );
            else keyboard(new KeyboardEvent('keydown', { key }));
            lastAction = time;
          }
        }
        frame = requestAnimationFrame(controller);
      } else frame = 0;
    };
    const connect = () => {
      if (!frame) frame = requestAnimationFrame(controller);
    };
    let scrollTimer: ReturnType<typeof setTimeout>;
    const saveScroll = () => {
      clearTimeout(scrollTimer);
      scrollTimer = setTimeout(rememberBrowsing, 150);
    };
    window.addEventListener('scroll', saveScroll);
    window.addEventListener('pagehide', rememberBrowsing);
    window.addEventListener('gamepadconnected', connect);
    if (windowsDesktop) window.addEventListener('focus', scanOnFocus);
    connect();
    const stopActivity = onActivity((failure) => {
      if (failure) error = 'Could not record session: ' + failure;
      else void reloadLibrary().catch((e) => (error = String(e)));
    });
    return () => {
      stopActivity();
      clearTimeout(scrollTimer);
      window.removeEventListener('scroll', saveScroll);
      window.removeEventListener('pagehide', rememberBrowsing);
      cancelAnimationFrame(frame);
      clearTimeout(installTimer);
      window.removeEventListener('gamepadconnected', connect);
      if (windowsDesktop) window.removeEventListener('focus', scanOnFocus);
      media?.removeEventListener?.('change', onSystemTheme);
    };
  });
</script>

{#snippet collectionNav()}
  <nav aria-label="Collections">
    {#each collections as item}<button
        title={item.name}
        class:active={!shelfName && collection === item.name}
        onclick={() => chooseCollection(item.name)}
        aria-current={!shelfName && collection === item.name
          ? 'page'
          : undefined}
        ><Icon name={item.icon} /><span>{item.name}</span><span
          class="nav-count">{count(item.name)}</span
        ></button
      >{/each}
  </nav>
{/snippet}

<svelte:window
  bind:innerWidth={viewportWidth}
  onresize={() => {
    if (window.innerWidth > 600) mobileNav = false;
  }}
  onkeydown={keyboard}
/>
<div
  class="app-shell"
  class:nav-right={active.layout.navigation === 'right'}
  class:nav-hidden={active.layout.navigation === 'hidden'}
  class:has-titlebar={desktop}
  style={`${tokens};--tile-width:${active.layout.tile_width}px;--nav-width:${active.layout.navigation_width}px;--details-width:${active.layout.details_width}px`}
>
  <a class="skip-link" href="#library">Skip to library</a>
  {#if mobileNav}<button
      class="nav-scrim"
      aria-label="Close navigation"
      onclick={() => (mobileNav = false)}
    ></button>{/if}
  <aside
    class:rail={compactRail}
    class="navigation"
    class:mobile-open={mobileNav}
    aria-label="Library navigation"
  >
    <a
      aria-label="The Launcher"
      title="The Launcher"
      class="brand"
      href="#library"
      onclick={() => chooseCollection('All games')}
      ><svg
        class="brand-symbol"
        width="30"
        height="30"
        viewBox="0 0 32 32"
        fill="currentColor"
        aria-hidden="true"
      >
        <path d="M3 4h7l8 12-8 12H3l8-12zM14 4h6l9 12-9 12h-6l8-12z" />
      </svg><span>The Launcher</span></a
    >
    {#if !compactRail || viewportWidth < 950}
      <div class="nav-section">Library</div>
      {@render collectionNav()}
    {/if}
    {#if shelves.length}
      <div class="nav-section">Saved collections</div>
      <nav aria-label="Saved collections">
        {#each shelves as shelf (shelf.name)}
          <button
            class:active={shelfName === shelf.name}
            aria-current={shelfName === shelf.name ? 'page' : undefined}
            title={shelf.name}
            onclick={() => openShelf(shelf)}
          >
            <Icon name="bookmark" size={18} /><span class="shelf-name"
              >{shelf.name}</span
            >
          </button>
        {/each}
      </nav>
    {/if}
    <div class="nav-section">Platforms</div>
    <nav aria-label="Platforms">
      {#each stores as store}<button
          title={store}
          class:active={!shelfName && collection === store}
          onclick={() => chooseCollection(store)}
          aria-current={!shelfName && collection === store ? 'page' : undefined}
          ><StoreIcon {store} /><span>{store}</span><span class="nav-count"
            >{count(store)}</span
          ></button
        >{/each}
    </nav>
    <div class="nav-spacer"></div>
    <nav class="nav-bottom" aria-label="Library tools">
      <button
        title="Hidden games"
        class:active={!shelfName && collection === 'Hidden'}
        onclick={() => chooseCollection('Hidden')}
        ><Icon name="eye" /><span>Hidden games</span><span class="nav-count"
          >{count('Hidden')}</span
        ></button
      ><button
        title="Preferences"
        onclick={() => {
          mobileNav = false;
          modal = 'settings';
        }}><Icon name="settings" /><span>Preferences</span></button
      >
    </nav>
    {#if demo && !compactRail}
      <div class="local-note" role="note" aria-label="Browser mode">
        <strong>Demo library</strong>
        Changes stay in this tab. Launch and import in the desktop app.
      </div>
    {/if}
  </aside>
  <div class="main-shell">
    {#if desktop}<Titlebar
        title={collection === 'All games'
          ? 'The Launcher'
          : `The Launcher — ${collection}`}
      />{/if}
    <header class="topbar">
      <Button
        variant="icon"
        class="nav-toggle"
        onclick={toggleNav}
        title="Toggle navigation"
        aria-label="Toggle navigation"
        aria-expanded={viewportWidth <= 600
          ? mobileNav
          : expanded && active.layout.navigation !== 'hidden'}
        ><Icon name="panel" /></Button
      >
      {#if compactRail && viewportWidth >= 950}{@render collectionNav()}{/if}
      <div class="search-field">
        <Icon name="search" size={18} /><input
          bind:this={searchInput}
          bind:value={query}
          placeholder={collection === 'Physical'
            ? 'Find a game, platform, or format'
            : 'Search library'}
          aria-label="Search games"
          aria-keyshortcuts="/ Control+k"
        />{#if query}<Button
            variant="icon"
            aria-label="Clear search"
            onclick={clearSearch}><Icon name="close" size={15} /></Button
          >{:else}<kbd>/</kbd>{/if}
      </div>
      <div class="topbar-actions">
        {#if windowsDesktop}
          <Button
            variant="icon"
            aria-label="Refresh game libraries"
            title="Refresh game libraries"
            onclick={() => (modal = 'sync')}
            ><Icon name="refresh" size={17} /></Button
          >
        {/if}
        <Button
          variant="secondary"
          class="import-button"
          aria-label="Import games"
          title="Import games"
          onclick={openImport}
          ><Icon name="download" size={17} /><span>Import games</span></Button
        ><Button
          aria-label="Add game"
          title="Add game"
          onclick={() => (modal = 'add')}
          ><Icon name="plus" size={18} /><span>Add game</span></Button
        >
      </div>
    </header>
    {#if !demo && !desktop}<div
        class="demo-banner"
        role="note"
        aria-label="Browser mode"
      >
        <Icon name="info" size={16} /><span
          >Open the desktop app for your local library, or <a href="?demo"
            >explore the demo collection</a
          >.</span
        >
      </div>{/if}
    <div
      class="library-layout"
      class:has-details={detailsOpen &&
        visibleSelected &&
        active.layout.details === 'right'}
    >
      <main id="library" bind:this={content} tabindex="-1">
        {#if featuredGames.length}
          <ContinuePlaying
            bind:this={showcase}
            games={featuredGames}
            title={recentGames.length
              ? 'Continue playing'
              : collection === 'Physical'
                ? 'On the shelf'
                : 'In your library'}
            browse={focusGame}
            {play}
            open={chooseGame}
            busy={pending > 0}
            {collapsed}
            toggle={toggleResume}
          />
        {/if}
        <div
          class="collection-bar"
          class:tools-below={active.layout.tools === 'bottom'}
        >
          <div class="collection-heading">
            <div>
              <h1>{shelfName || collection}</h1>
              {#if collection === 'Game Pass'}
                <p>PC and console catalogs. Xbox checks your subscription.</p>
              {:else if collection === 'Xbox' && windowsDesktop}
                <p>
                  Your Xbox purchases and installs. Find subscription games in
                  Game Pass.
                </p>
              {:else if collection === 'Epic' && windowsDesktop}
                <p>
                  Games from the local Epic library. Epic checks access when you
                  install.
                </p>
              {:else if collection === 'Hidden'}
                <p>Open a game to restore it to your library.</p>
              {/if}
            </div>
            <span class="collection-total">{visible.length}</span>
          </div>
          <div
            class="library-controls"
            class:controls-bottom={active.layout.tools === 'bottom'}
          >
            <Button
              variant="secondary"
              class="filter-toggle"
              title="Library filters"
              aria-label="Library filters"
              onclick={() => (modal = 'filters')}
            >
              <Icon name="filters" size={16} /><span
                >{ruleLabels.length
                  ? `Filters (${ruleLabels.length})`
                  : 'Filters'}</span
              >
            </Button>
            <div class="view-controls">
              {#if copies.size}
                <label
                  class="installed-filter"
                  title="Show store copies separately"
                  ><input
                    type="checkbox"
                    aria-label="Show store copies separately"
                    bind:checked={separate}
                  />Separate copies</label
                >
              {/if}

              {#if collection === 'Xbox'}
                <label class="sort-control"
                  ><span class="sr-only">Xbox filter</span>
                  <select bind:value={xboxFilter}>
                    <option value="all">All Xbox</option>
                    <option value="owned">Owned</option>
                    <option value="console">Console only</option>
                    <option value="pc">PC</option>
                    <option value="installed">Installed</option>
                  </select></label
                >
              {:else if collection !== 'Physical'}<label
                  class="installed-filter"
                  ><input
                    type="checkbox"
                    bind:checked={installedOnly}
                    onchange={(e) => {
                      if (e.currentTarget.checked) rules.uninstalled = false;
                    }}
                  />Installed</label
                >{/if}<label class="sort-control"
                ><span class="sr-only">Sort games</span><select
                  bind:value={sort}
                  ><option value="name">Title A–Z</option><option value="recent"
                    >Recently played</option
                  ><option value="playtime">Most played</option><option
                    value="added">Recently added</option
                  ></select
                ></label
              >{#if view !== 'list'}<label
                  class="density-control"
                  title="Cover size"
                  ><span class="sr-only">Cover size</span><input
                    type="range"
                    min="130"
                    max="320"
                    step="10"
                    value={active.layout.tile_width}
                    oninput={(event) =>
                      setTileWidth(Number(event.currentTarget.value))}
                    onchange={saveTileWidth}
                    aria-label="Cover size"
                  /></label
                >
              {/if}
              <div class="view-switch" aria-label="Library view">
                {#each [{ value: 'grid', icon: 'grid', label: 'Grid view' }, { value: 'shelf', icon: 'shelf', label: 'Shelf view' }, { value: 'list', icon: 'list', label: 'List view' }] as option}<button
                    class:active={view === option.value}
                    title={option.label}
                    aria-label={option.label}
                    aria-pressed={view === option.value}
                    onclick={() => setView(option.value as View)}
                    ><Icon name={option.icon} size={18} /></button
                  >{/each}
              </div>
            </div>
          </div>
        </div>
        {#if activeStore}
          {@const store = activeStore}
          <div class="mb-4 flex flex-wrap items-center gap-2">
            <Button
              variant="secondary"
              disabled={storeScanning[store]}
              onclick={() => refreshStore(store, true)}
              ><Icon name="refresh" />{storeScanning[store]
                ? 'Refreshing…'
                : 'Refresh library'}</Button
            >
            {#if store === 'Xbox' || store === 'Epic'}
              <Button
                variant="secondary"
                onclick={() =>
                  task(() => command<void>('open_store_library', { store }))}
                >{store === 'Epic'
                  ? 'Open Epic library'
                  : 'Open Microsoft Store library'}</Button
              >
            {/if}
            {#if store === 'Xbox'}
              <Button
                variant="secondary"
                disabled={xboxSignInPending}
                onclick={syncXboxPurchases}>Sync Xbox purchases</Button
              >
              {#if xboxSignInCode}
                <Button variant="secondary" onclick={cancelXboxSignIn}
                  >Cancel sign-in</Button
                >
              {/if}
            {/if}
            {#if store === 'Game Pass'}
              <div class="flex items-center gap-2">
                <label for="game-pass-plan">Plan</label>
                <select
                  id="game-pass-plan"
                  bind:value={gamePassPlan}
                  onchange={(event) =>
                    localStorage.setItem(
                      'launcher-game-pass-plan',
                      event.currentTarget.value,
                    )}
                >
                  <option value="all">All plans</option>
                  {#each Object.entries(gamePassPlans) as [plan, label]}
                    <option value={plan}>{label}</option>
                  {/each}
                </select>
              </div>
            {/if}
            <span class="field-hint" role="status">{storeMessage[store]}</span>
          </div>
          {#if store === 'Xbox'}
            <p class="field-hint" role="status">
              {#if xboxSignInCode}
                Approve purchases and activity sync in your browser with code <strong
                  >{xboxSignInCode}</strong
                >.
              {:else if xboxSignInMessage}
                {xboxSignInMessage}
              {:else if ownershipDate}
                Xbox ownership cache dated {ownershipDate}.
              {/if}
            </p>
          {/if}
        {/if}
        {#if ruleLabels.length || shelfName}
          <div class="applied-filters">
            {#if shelfName}<span>{collection}</span>{/if}
            {#each ruleLabels as label}<span>{label}</span>{/each}
            <button onclick={resetFilters}
              ><Icon name="close" size={14} />Clear filters</button
            >
          </div>
        {/if}
        {#if loading}<div class="empty-state">
            <Icon name="shelf" size={44} />
            <h2>Opening your collection…</h2>
          </div>
        {:else if fatal}<div class="empty-state">
            <h2>Your library needs attention</h2>
            <p>{fatal}</p>
            <p>Your existing files have not been overwritten.</p>
          </div>
        {:else if !visible.length}<div class="empty-state">
            <div class="empty-cases">
              <span></span><span><Icon name="gamepad" size={42} /></span><span
              ></span>
            </div>
            <h2>
              {library.games.length
                ? 'No games on this shelf'
                : 'Your library is empty'}
            </h2>
            <p>
              {library.games.length
                ? 'Try another search or collection to find what you’re looking for.'
                : 'Add a game from your device or import a store library.'}
            </p>
            <div class="empty-actions">
              {#if library.games.length}<Button
                  variant="secondary"
                  onclick={() => {
                    resetFilters();
                    chooseCollection('All games');
                  }}>Show all games</Button
                >{:else}<Button onclick={() => (modal = 'add')}
                  ><Icon name="plus" />Add your first game</Button
                ><Button variant="secondary" onclick={openImport}
                  >Import a library</Button
                >{/if}
            </div>
          </div>
        {:else}
          <ContextMenu.Root bind:open={menuOpen}>
            <ContextMenu.Trigger
              bind:ref={grid}
              class={`games ${view}-view`}
              aria-label="Games"
              oncontextmenu={targetGame}
              onpointerdown={(e) => {
                if (e.pointerType !== 'mouse') targetGame(e);
              }}
            >
              {#each rendered as game, index (identity(game))}
                {@const action = gameAction(game)}
                <div class="game-entry" data-game-index={index}>
                  <button
                    class="game-card"
                    title={game.name}
                    class:selected={selectedKey === identity(game)}
                    data-selected={selectedKey === identity(game)}
                    onclick={() => chooseGame(game)}
                    ondblclick={() => play(game)}
                  >
                    {#if view === 'list'}<Cover {game} url={coverUrl(game)} />
                    {:else}<GameCase {game} url={coverUrl(game)} />{/if}
                    <div class="game-caption">
                      <span class="game-name">{game.name}</span><span
                        class="game-source"
                        aria-hidden="true"
                        >{game.target.kind === 'physical'
                          ? game.target.platform
                          : !separate && copies.has(game)
                            ? copies.get(game)?.map(copyPlatform).join(' · ')
                            : game.target.kind === 'xbox_store' &&
                                game.target.account_owned
                              ? 'Xbox / Owned'
                              : game.target.kind === 'xbox_store' &&
                                  game.target.game_pass
                                ? 'Game Pass'
                                : source(game)}{view === 'list'
                          ? ` / ${game.metadata.genres[0] || 'Game'}`
                          : ''}</span
                      >{#if view !== 'list' && sort === 'playtime' && trackedPlaytime(game) != null}<span
                          class="game-meta"
                          >{playtime(trackedPlaytime(game))} played</span
                        >{:else if game.metadata.activity && game.metadata.activity.progress !== 'unsorted'}
                        <span class="game-meta game-progress" aria-hidden="true"
                          >{progressLabels[
                            game.metadata.activity.progress
                          ]}</span
                        >
                      {/if}
                    </div>
                    {#if view === 'list'}<span
                        class="list-last-played"
                        aria-hidden="true"
                        >{sort === 'playtime'
                          ? playtime(trackedPlaytime(game))
                          : lastPlayed(game.last_launched)}</span
                      >{/if}<span
                      aria-hidden="true"
                      class="installation"
                      class:installed={game.installed === true}
                      >{isConsoleOnly(game)
                        ? 'Console only'
                        : game.target.kind === 'physical'
                          ? game.target.format
                          : installChecks[identity(game)] &&
                              game.installed !== true
                            ? 'Checking install'
                            : game.installed === true
                              ? 'Installed'
                              : game.installed === false
                                ? 'Not installed'
                                : 'Local'}</span
                    ></button
                  ><button
                    class="favorite-button"
                    class:is-favorite={game.favorite}
                    aria-label={`${game.favorite ? 'Unfavorite' : 'Favorite'} ${game.name}`}
                    aria-pressed={game.favorite}
                    onclick={() =>
                      task(() =>
                        updateGame(game, { favorite: !game.favorite }),
                      )}><Icon name="heart" size={16} /></button
                  >
                  <div class="card-actions">
                    {#if isLaunchable(game)}<button
                        class="card-play"
                        aria-label={`${action.verb} ${game.name}`}
                        onclick={() => play(game)}
                        ><Icon name={action.icon} size={15} /></button
                      >{/if}<button
                      class="card-info"
                      aria-label={`Open ${game.name} details`}
                      onclick={() => chooseGame(game)}
                      ><Icon name="info" size={15} /></button
                    >
                  </div>
                </div>{/each}
            </ContextMenu.Trigger>
            {#if menuGame}
              {@const item = menuGame}
              {@const action = gameAction(item)}
              <ContextMenu.Portal>
                <ContextMenu.Content
                  class="game-menu"
                  aria-label={item.name}
                  collisionPadding={12}
                >
                  <div class="menu-caption">{item.name}</div>
                  {#if isLaunchable(item)}
                    <ContextMenu.Item
                      disabled={pending > 0}
                      onSelect={() => play(item)}
                      ><Icon
                        name={action.icon}
                        size={16}
                      />{action.label}</ContextMenu.Item
                    >
                  {/if}
                  <ContextMenu.Item onSelect={() => chooseGame(item)}
                    ><Icon name="info" size={16} />Game details</ContextMenu.Item
                  >
                  {#if !separate && copies.has(item)}
                    <ContextMenu.Separator />
                    {#each copies.get(item) ?? [] as copy}
                      <ContextMenu.Item onSelect={() => chooseGame(copy)}
                        ><Icon name="copy" size={16} />Open {copyPlatform(copy)} copy</ContextMenu.Item
                      >
                    {/each}
                  {/if}
                  <ContextMenu.Separator />
                  <ContextMenu.Item
                    onSelect={() =>
                      task(() =>
                        updateGame(item, { favorite: !item.favorite }),
                      )}
                    ><Icon name="heart" size={16} />{item.favorite
                      ? 'Remove from favorites'
                      : 'Add to favorites'}</ContextMenu.Item
                  >
                  <ContextMenu.Item onSelect={() => manageGame(item, 'edit')}
                    ><Icon name="edit" size={16} />Edit game</ContextMenu.Item
                  >
                  <ContextMenu.Item onSelect={() => manageGame(item, 'artwork')}
                    ><Icon name="image" size={16} />Artwork</ContextMenu.Item
                  >
                  <ContextMenu.Item
                    onSelect={() => manageGame(item, 'metadata')}
                    ><Icon name="refresh" size={16} />Find metadata</ContextMenu.Item
                  >
                  <ContextMenu.Separator />
                  <ContextMenu.Item
                    onSelect={() =>
                      task(() => updateGame(item, { hidden: !item.hidden }))}
                    ><Icon name="eye" size={16} />{item.hidden
                      ? 'Restore to library'
                      : 'Hide from library'}</ContextMenu.Item
                  >
                </ContextMenu.Content>
              </ContextMenu.Portal>
            {/if}
          </ContextMenu.Root>
          {#if rendered.length < visible.length}<div
              class="load-more"
              bind:this={loadSentinel}
            >
              <Button variant="secondary" onclick={() => (renderLimit += 80)}
                >Show more games ({visible.length - rendered.length} remaining)</Button
              >
            </div>{/if}{/if}
        <footer class="library-footer">
          <span
            ><Icon name="shelf" size={15} />{count('All games')} games in your collection</span
          >{#if active.layout.show_shortcuts}<span class="keyboard-hints"
              ><kbd>↑</kbd><kbd>↓</kbd> Browse <kbd>Enter</kbd> Details
              <kbd>Esc</kbd> Back</span
            >{/if}
        </footer>
      </main>
      {#if detailsOpen && visibleSelected && active.layout.details === 'right'}<aside
          class="detail-panel"
        >
          {@render details(visibleSelected)}
        </aside>{/if}
    </div>
    {#if notice || metadataRunning}<div
        class="status-bar"
        class:error-status={Boolean(error)}
        role={error ? 'alert' : 'status'}
      >
        <Icon
          name={error
            ? 'info'
            : pending || metadataRunning
              ? 'refresh'
              : 'check'}
          size={16}
        /><span>{notice}</span>
        {#if metadataRunning}<Button
            variant="ghost"
            onclick={() => (stopMetadata = true)}>Stop fetching</Button
          >{/if}<Button
          variant="icon"
          aria-label="Dismiss notification"
          onclick={() => {
            error = '';
            status = '';
          }}><Icon name="close" size={16} /></Button
        >
      </div>{/if}
    {#if warnings.length}<details class="warning-tray">
        <summary
          >{warnings.length} import or metadata {warnings.length === 1
            ? 'warning'
            : 'warnings'}</summary
        >{#each warnings as warning}<p>{warning}</p>{/each}
      </details>{/if}
  </div>
</div>

{#snippet details(game: Game)}
  <GameDetails
    bind:this={gameDetails}
    {game}
    cover={coverUrl(game)}
    close={() => (detailsOpen = false)}
    saveActivity={(progress, minutes) => saveActivity(game, progress, minutes)}
    play={() => play(game)}
    favorite={() => task(() => updateGame(game, { favorite: !game.favorite }))}
    edit={() => (modal = 'edit')}
    artwork={() => {
      imageChoices = [];
      modal = 'artwork';
    }}
    metadata={openMetadata}
    remove={() => (modal = 'remove')}
    hidden={() =>
      task(async () => {
        await updateGame(game, { hidden: !game.hidden });
        detailsOpen = false;
      })}
    openLink={(index) =>
      task(async () => {
        await command('open_game_link', {
          target: $state.snapshot(game.target),
          index,
        });
      })}
    busy={pending > 0}
  >
    {#if !separate && copies.has(game)}
      <label class="store-copy"
        >Store copy
        <select
          value={identity(game)}
          onchange={(event) => (selectedKey = event.currentTarget.value)}
        >
          {#each copies.get(game) ?? [] as copy}
            <option value={identity(copy)}
              >{copyPlatform(copy)} · {isConsoleOnly(copy)
                ? 'Browse only'
                : copy.installed === true
                  ? 'Installed'
                  : copy.installed === false
                    ? 'Not installed'
                    : 'Not checked'}</option
            >
          {/each}
        </select>
      </label>
      <label class="check-label"
        ><input
          type="checkbox"
          checked={preferred.has(identity(game))}
          onchange={(e) => rememberCopies(game, e.currentTarget.checked)}
        />Prefer this copy on this device</label
      >
    {/if}
    {#if game.installed !== true && installChecks[identity(game)]}
      <p class="field-hint" role="status">
        Checking for installation. Follow progress in {source(game)}.
      </p>
    {/if}
  </GameDetails>
{/snippet}
{#if detailsOpen && visibleSelected && active.layout.details !== 'right' && !modal}<Modal
    {error}
    title="Game details"
    close={() => (detailsOpen = false)}
    wide
    page
    ><div class="detail-modal">{@render details(visibleSelected)}</div></Modal
  >{/if}
{#if modal === 'add' || modal === 'edit'}<GameEditor
    game={modal === 'edit' ? selected : null}
    defaultPhysical={collection === 'Physical'}
    close={() => (modal = null)}
    save={saveGame}
    {pick}
  />
{:else if modal === 'sync'}
  <Modal title="Refresh game libraries" close={() => (modal = null)}>
    <p class="muted">
      Scan your PC and refresh store catalogs. For custom folders or a Steam
      account import, use Import games.
    </p>
    <div class="sync-stores">
      {#each syncCounts as { store, installed, total }}
        <div class="sync-row">
          <div>
            <strong>{store}</strong>
            <span>{installed} installed · {total} entries</span>
            <p>{syncDescriptions[store]}</p>
            {#if storeScanning[store] || storeMessage[store]}
              <p role="status" class:danger={syncFailed[store]}>
                {storeScanning[store]
                  ? 'Refreshing\u2026'
                  : storeMessage[store]}
              </p>
            {/if}
          </div>
          <Button
            variant="icon"
            title={`Refresh ${store}`}
            aria-label={`Refresh ${store}`}
            disabled={storeScanning[store]}
            onclick={() => refreshStore(store, true)}
            ><Icon name="refresh" size={17} /></Button
          >
        </div>
      {/each}
    </div>
    <div class="form-actions">
      <Button variant="secondary" onclick={() => (modal = null)}>Close</Button>
      <Button
        disabled={syncBusy}
        onclick={() =>
          Promise.all(syncStores.map((store) => refreshStore(store, true)))}
        ><Icon name="refresh" size={16} />{syncBusy
          ? 'Refreshing\u2026'
          : 'Refresh all'}</Button
      >
    </div>
  </Modal>
{:else if modal === 'filters'}
  <ShelfFilters
    games={library.games}
    {current}
    {shelves}
    {separate}
    apply={applyShelf}
    close={() => (modal = null)}
    remove={() => {
      if (saveShelves(shelves.filter((s) => s.name !== shelfName)))
        resetFilters();
      modal = null;
    }}
  />
{:else if modal === 'settings'}<Preferences
    {workspace}
    {settings}
    fill={(mode) => {
      modal = null;
      previewWorkspace = null;
      void task(() => automaticMetadata(library.games, mode === 'covers'));
    }}
    cleanup={cleanArtworkCache}
    preview={(draft) => (previewWorkspace = draft)}
    close={() => {
      modal = null;
      previewWorkspace = null;
    }}
    save={async (nextWorkspace: Workspace, nextSettings: Settings) => {
      if (!demo) {
        await command('save_preferences', {
          workspace: $state.snapshot(nextWorkspace),
          settings: $state.snapshot(nextSettings),
        });
      }
      const preset = skinPreset(
        nextWorkspace.layouts[nextWorkspace.active].skin,
      );
      if (preset && preset !== effectiveAppearance) setAppearance(preset);
      workspace = $state.snapshot(nextWorkspace);
      settings = $state.snapshot(nextSettings);
      status = 'Preferences saved';
    }}
    backup={async () => {
      if (await command('backup_library')) status = 'Backup exported';
    }}
    restore={async () => {
      if (metadataRunning || pending > 0)
        throw new Error(
          'Wait for background work to finish before restoring. Stop metadata fetching from the status bar if needed.',
        );
      previewWorkspace = null;
      modal = 'restore';
    }}
    folder={() =>
      task(async () => {
        await command('open_library_folder');
      })}
  />
{:else if modal === 'import'}<Modal
    {error}
    title="Import games"
    close={() => {
      modal = null;
      apiKey = '';
    }}
    ><form
      onsubmit={(event) => {
        event.preventDefault();
        importGames();
      }}
    >
      <p class="muted">
        Import adds games without replacing your custom titles, favorites, or
        artwork. Your game files stay where they are.
      </p>
      <label
        >Library<select
          bind:value={importSource}
          onchange={() => (importRoot = '')}
          ><option>Steam</option><option>Epic</option><option>Xbox</option
          >{#if windowsDesktop}<option>EA</option><option>Battle.net</option
            ><option>GOG</option><option>Ubisoft Connect</option><option
              >Game Pass</option
            >{/if}</select
        ></label
      >
      {#if importSource === 'Game Pass'}<label
          >Catalog market<select bind:value={gamePassMarket}
            ><option value="">Windows region</option><option value="GB"
              >United Kingdom</option
            ><option value="US">United States</option><option value="CA"
              >Canada</option
            ><option value="AU">Australia</option><option value="DE"
              >Germany</option
            ><option value="FR">France</option></select
          ></label
        >
        <p class="field-hint">
          Future Game Pass refreshes use this market. Xbox checks your plan and
          availability when you open a title.
        </p>{:else if importSource === 'EA' || importSource === 'Battle.net' || importSource === 'GOG' || importSource === 'Ubisoft Connect'}
        <p class="field-hint">
          Scans registered Windows installations. Games you own but have not
          installed are not imported.
        </p>
      {:else if importSource !== 'Xbox'}<label
          >{importSource === 'Epic' ? 'Manifest folder' : 'Library folder'}
          <div class="input-action">
            <input
              bind:value={importRoot}
              placeholder="Detect automatically"
            /><Button
              variant="secondary"
              type="button"
              onclick={() =>
                task(async () => {
                  importRoot = (await pick('folder')) ?? importRoot;
                })}>Browse</Button
            >
          </div></label
        >{/if}{#if importSource === 'Steam'}<details>
          <summary>Include owned, uninstalled games</summary><label
            >SteamID64<input
              bind:value={accountId}
              inputmode="numeric"
              placeholder="Your numeric Steam account ID"
            /></label
          ><label
            >Steam Web API key<input
              type="password"
              bind:value={apiKey}
              autocomplete="off"
            /></label
          >
          <p class="field-hint">Used for this import only. Never saved.</p>
        </details>{/if}
      <div class="form-actions">
        <Button
          type="button"
          variant="secondary"
          onclick={() => {
            modal = null;
            apiKey = '';
          }}>Cancel</Button
        ><Button
          disabled={pending > 0 ||
            (importSource === 'Game Pass' && storeScanning['Game Pass'])}
          >{pending ? 'Importing…' : 'Import library'}</Button
        >
      </div>
    </form></Modal
  >
{:else if modal === 'metadata' && selected}<Modal
    {error}
    title="Find game information"
    close={() => (modal = null)}
    ><form
      onsubmit={(event) => {
        event.preventDefault();
        findMetadata();
      }}
    >
      <label
        >Search Steam
        <div class="input-action">
          <input bind:value={metadataQuery} /><Button
            variant="secondary"
            disabled={pending > 0}>Search</Button
          >
        </div></label
      >
    </form>
    {#if settings.artwork_provider === 'SteamGridDb'}<label
        >SteamGridDB session key<input
          type="password"
          bind:value={sessionArtKey}
          autocomplete="off"
        /></label
      >{/if}<label class="check-label"
      ><input type="checkbox" bind:checked={replaceMetadata} />Replace existing
      metadata and artwork</label
    >
    <div class="match-results">
      {#each matches as match}<button
          class="match-result"
          disabled={pending > 0}
          onclick={() => fetchMetadata(match.app_id)}
          ><span>{match.name}</span><span class="muted"
            >Steam #{match.app_id}</span
          ><Icon name="plus" size={16} /></button
        >{/each}
    </div>
    {#if selected.target.kind === 'steam' || selected.metadata.steam_app_id}<Button
        disabled={pending > 0}
        onclick={() => fetchMetadata()}>Fetch linked game information</Button
      >{/if}</Modal
  >
{:else if modal === 'artwork' && selected}<Modal
    {error}
    title="Give it a new cover"
    close={() => (modal = null)}
    ><div class="backup-actions">
      <Button variant="secondary" onclick={chooseLocalCover}
        ><Icon name="folder" />Choose a local cover</Button
      ><Button
        variant="secondary"
        onclick={() =>
          task(async () => {
            if (!selected) return;
            await updateGame(selected, { cover: null });
            modal = null;
          })}
        >Use {selected.target.kind === 'physical' ||
        selected.target.kind === 'executable'
          ? 'platform icon'
          : 'store logo'}</Button
      >
    </div>
    <hr />
    <label
      >Browse artwork<select
        bind:value={imageKind}
        onchange={() => (imageChoices = [])}
        ><option value="cover">Covers</option><option value="background"
          >Backgrounds</option
        ><option value="logo">Logos</option></select
      ></label
    >{#if settings.artwork_provider === 'SteamGridDb'}<label
        >SteamGridDB session key<input
          type="password"
          bind:value={sessionArtKey}
          autocomplete="off"
        /></label
      >{/if}<Button
      variant="secondary"
      disabled={pending > 0}
      onclick={browseArtwork}>Find artwork</Button
    >
    <div class="artwork-results">
      {#each imageChoices as choice (choice)}<ArtworkChoice
          {choice}
          disabled={pending > 0}
          select={() => useArtwork(choice)}
        />{/each}
    </div>
    <p class="field-hint">
      Link this game to Steam in Find metadata if no artwork is available.
    </p></Modal
  >
{:else if modal === 'remove'}<Modal
    {error}
    title="Remove this game?"
    close={() => (modal = null)}
    ><p>
      Remove {selected?.name} from your collection? Its files will stay on your device.
    </p>
    <div class="form-actions">
      <Button variant="secondary" onclick={() => (modal = null)}
        >Keep game</Button
      ><Button disabled={pending > 0} onclick={removeGame}>Remove game</Button>
    </div></Modal
  >
{:else if modal === 'restore'}<Modal
    {error}
    title="Restore your library?"
    close={() => (modal = null)}
    ><p>
      Choose a library backup to replace your current collection. Export a
      backup first if you want to keep the current entries.
    </p>
    <div class="form-actions">
      <Button variant="secondary" onclick={() => (modal = null)}>Cancel</Button
      ><Button
        disabled={pending > 0}
        onclick={() =>
          task(async () => {
            if (!(await command('restore_library'))) return;
            await reload();
            selectedKey = null;
            modal = null;
            status = 'Library restored';
          })}>Choose backup</Button
      >
    </div></Modal
  >{/if}
