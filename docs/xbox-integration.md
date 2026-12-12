# Xbox and Game Pass integration

On Windows, saved games appear immediately while The Launcher scans local Xbox installs and refreshes the regional PC and console Game Pass catalogs in the background. Returning to the launcher checks local installs again. **Refresh library** is available in both collections.

**Xbox** shows purchases and local Xbox installs outside the subscription catalog. **Game Pass** shows the regional catalog, including installed subscription games. Purchases in the catalog appear on both shelves. Each shelf refreshes independently. Matching PC and console versions share a card. Use **Store copy** to switch versions or **Show store copies separately** to see each listing. Console-only entries support browsing and favorites with no Windows install or launch action.

## Xbox purchases

The default scan opens the Xbox app's local `AsyncCache.db` read-only. It reads product summaries and active permanent entitlements, excluding trials, shared access, subscription access and add-ons. On startup and manual refresh, uncertain PC support is checked against Microsoft's public product catalog by product ID. The launcher labels console-only games separately and shows the cache date when available. A package in the catalog does not guarantee that an older product is still supported.

Cache imports are additive. They cannot prove a complete or current account library and never clear prior purchases. Open the Xbox app to refresh its cache or use the signed-in sync below. Signed-in sync reconciles ownership against the returned games.

On Windows, choose **Xbox → Sync Xbox purchases** and approve the code on Microsoft's sign-in page. The Launcher imports active PC and console game purchases exposed by Microsoft, including games you have never installed, and merges installed matches by product ID or package family. Choose **Install with Xbox** on an uninstalled PC purchase. Run the same action to update the saved purchase list. The import keeps account credentials in memory for that run and saves the game entries for offline browsing. It uses the Store collection route from [Xbox Owned Library](https://github.com/sharkusmanch/playnite-xbox-owned-library), which relies on an undocumented Microsoft endpoint and can change independently of The Launcher.

## Xbox activity

The Xbox app cache supplies features, content ratings, recent cloud play dates and achievement counts where available. Achievement imports require a single local profile and use only its records.

**Sync Xbox purchases** also requests title history and MinutesPlayed from Xbox Live during the same sign-in. The stats request includes games without a last-played date. If title history is empty or unavailable, the launcher can still request time for Xbox title IDs found locally for purchases, installations and games with cached achievements. Matching uses Store product IDs and Xbox title IDs. The sync result distinguishes service errors, missing minutes and unmatched results. Missing stats keep existing playtime, and an unavailable history service does not prevent purchase sync. Activity alone never adds purchases. Use **Most played** to sort by reported time. An unavailable value means no total is recorded for that copy.

## Xbox installs

The Launcher discovers Store-signed packages for the current Windows user with a registered Start menu app and evidence of a game installation in Gaming Services or a `MicrosoftGame.config` manifest. It uses the registered Windows app ID and the localized Start menu name. Games launch through `shell:AppsFolder\<PackageFamilyName>!<AppId>`. This covers modern Xbox PC titles and avoids adding unrelated Store apps. Older packages without these game markers can still require manual addition. Existing library entries keep their edits and history.

A previously discovered game opens its Microsoft Store page by product ID when the manifest provides a StoreId. A missing or all-zero ID uses a unique package family match. An unedited placeholder with the same local name can fold into a single matching catalog record. Edited copies are retained. A matched Game Pass entry opens its product page in Xbox. **Open Microsoft Store library** opens the signed-in Store library, including purchases that have never been installed on this PC. Playnite’s built-in Xbox integration includes Game Pass titles from play history, including titles a subscription no longer covers.

## Game Pass

The **Game Pass** collection shows the public regional catalogs for PC Game Pass, Essential, Premium, and Ultimate. Use **Plan** to see the selected tier. This includes partner listings such as EA Play for tiers that carry them. The Xbox app checks your account and can hand off installation to a partner client.

The last successful catalog remains available offline and is checked on startup when its cache is over 24 hours old. Daily checks fetch details for newly listed products. The refresh button rechecks the full catalog immediately. Product IDs and package families link installed games to catalog records. Catalog-only titles appear under Game Pass. Catalog membership alone never marks a game as owned. If a title leaves the catalog, it stops appearing in Game Pass while saved user edits and history are retained. Microsoft’s feed provides no consistent package-family match for some partner titles and bundles.

**Install with Xbox** opens the product page in the Xbox app. Choose the install location and start the download there. After the handoff, The Launcher checks periodically for up to two hours while its window is visible. The button changes to **Play** when Windows registers a matching installed package.

## References

- Playnite’s [Xbox extension](https://github.com/JosefNemec/PlayniteExtensions/blob/master/source/Libraries/XboxLibrary/XboxLibrary.cs) and [Microsoft Store activation documentation](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-store-app).
- [Microsoft’s GDK PC installation overview](https://learn.microsoft.com/en-us/xbox/gdk/docs/features/common/packaging/packaging-flatfileinstall) and [StoreContext documentation](https://learn.microsoft.com/en-us/uwp/api/windows.services.store.storecontext).
- The [Subscription Libraries Playnite extension](https://github.com/daltonstates/Playnite-Xbox-Game-Pass-Subscription-Games) uses the same public Game Pass collection and Xbox install handoff.
