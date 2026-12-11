# phoenix-shop-ui

The collectibles shop and the quest helpers of Fenix.

## What it holds

- `model.rs`: shop data, parsing of the storefront and pricing payloads, layout numbers taken from the client CSS.
- `catalog.rs`: the Shop all filters (item type, colors, themes, sort select, docked or floating filter bar) and the search results grid.
- `collection.rs`: a collection page (hero or banner, breadcrumb, dense product grid, fresh drops, footer tabs).
- `buy.rs`: the purchase and gift modal (friend picker, review step, demo invoice) and the charge rules.
- `pdp.rs`: the product detail modal (preview rail, member price, buy and gift buttons).
- `look.rs`: the "get this look" data plus the small item preview and skeleton.
- `page.rs`: the shop page itself (header tabs, game shop menu, cards, carousels, hero, marketing tiles, picks feed, search), generic over `H: ShopHost`.
- `host.rs`: `ShopHost: AppHost`, the few things the page needs from the app (product and purchase modals, the guarded wishlist write, the purchase confirm and modal state, the friend list, sidebar width, localized placeholders).
- `quest.rs`: quest video sizing.
- `quests.rs`: the Quests page (parsing, sort and filters, tiles, sponsored hero, claimed tab, popouts, home hero seen store), generic over `H: QuestHost`.
- `quest_bar.rs`: the quest progress bar above the user panel and its expanded card.
- `quest_modals.rs`: the quest video modal and the disclosure modal.
- `QuestHost: ShopHost` in `host.rs`: guarded quest writes, quest menus, the orbs shop route, the verified badge and the viewport height.

## Dependencies

`phoenix-api`, `phoenix-backend`, `phoenix-base`, `phoenix-host`, `phoenix-i18n`, `phoenix-media`, `phoenix-modals-ui`, `phoenix-model`, `phoenix-text`, `phoenix-theme`, `phoenix-ui-kit`, gpui and gpui-component.

## Used by

`phoenix-app`, which implements `ShopHost` for `PhoenixApp` in `ui/shop_page.rs` and `QuestHost` in `ui/quests_page.rs`, and reexports the modules.

## Tests

`cargo test -p phoenix-shop-ui`
