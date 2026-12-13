# Visual design

The game library uses system fonts, quiet surfaces and a single accent for selected items and primary actions. Cover art and the recent game backdrop supply most of the color.

## Palette

The dark preset pairs a charcoal canvas (`#121417`) with a lighter navigation rail (`#191c20`) and mint controls (`#70e6c1`). The light preset uses deep teal (`#00715c`) on off-white (`#f8f9fa`). Preferences previews changes throughout the shell and dialogs. The launcher updates exact matches for retired presets and preserves custom colors.

## Glass and launch feedback

The featured image extends behind the header and fades under the library controls. Game banners fade into the details surface. Menus and dialogs use a translucent tint and a fine edge highlight, with solid surfaces when reduced transparency is requested or backdrop blur is unavailable.

When the desktop accepts a launch, the matching displayed disc slides out, turns once and settles back over 1.05 seconds. The animation runs alongside the library refresh. It indicates dispatch only. Store installation links, failures and reduced-motion mode skip the animation.

## Composition and behavior

The console dashboard puts collection tabs and search above a full-width game backdrop. A compact platform rail expands to show names, counts and saved collections. On narrow screens the tabs move into that rail, and phones use a drawer.

Continue playing features up to four recently played, installed games. Without a launch history the first four visible games appear instead. The Physical collection has its own showcase. The heading toggles the showcase, and the collapsed state persists. List view and text searches keep it out of the way.

Game cases carry a platform strip and a cover. The featured game and its details show a disc beside the case for digital games and physical discs, or a cartridge for cartridge formats. Other physical formats show the case alone. The disc on digital games is decorative. Only the launch target determines available actions.

The collection title, count, filters, sort and view controls share a row when space allows. On smaller screens the controls wrap and cover sizing remains available in Preferences. Grid cards place the platform and install state below the artwork. Play and Details shortcuts appear on hover or keyboard focus. Game details open in a dialog or a side panel that follows keyboard and controller selection.

Grid wraps portrait cases. Shelf angles the cases and adds a shelf edge. List uses compact rows. Cards progressively render in batches of 80; scrolling or Show more reveals further entries. Keyboard navigation reveals its next batch automatically.

Missing or unreadable covers show the store logo on a plain surface. Game Pass uses Xbox branding. Local executables and physical copies use monitor and disc icons. These assets ship with the app and work offline. Local images load through the bounded native thumbnail queue.

Empty libraries invite adding or importing games. Filtered-empty states offer a reset. Errors appear in dialogs and the status bar; imported-file warnings remain inspectable. Destructive removal requires confirmation and never deletes game files. Workspace previews can be canceled without saving.

Keyboard users can use Tab, arrows, Enter/Space, Escape, `/`, and Ctrl/Cmd+K. Search and form controls retain normal editing keys. Up from the first row focuses the featured action. Left and Right cycle the featured game, and Down returns to its library case. Controller shoulder buttons also cycle the showcase. Controllers use the browser Gamepad API for shelf movement, confirm, and back; real WebView2/controller validation is still required. Motion respects reduced-motion preferences; visible focus appears immediately. Automated accessibility scans cover the default library and details dialog, not every possible custom skin or real screen reader.

## Captures

The images in `screenshots/rewrite/` document an earlier version of the Svelte screens using a demo catalogue of real store games with hotlinked Steam CDN artwork in the explicit browser demo. They are not native Windows captures.
