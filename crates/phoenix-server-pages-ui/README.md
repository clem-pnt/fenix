# phoenix-server-pages-ui

Server settings pages of Fenix, generic over the `Host: ModalsHost` trait defined in `src/lib.rs`.

Contents:
- `safety`, `automod`, `integrations`, `onboarding`, `tag`, `boost`, `analytics`, `template`, `presence`, `delete`, `expr_upload`, `guide_editors`, `community`: the server settings sections and their shared store.
- `boost_layer`: the full screen "Boost this server" layer, with the `BoostHost` trait for its CTA buttons.
- `guild_template`: the guild template link modal, its state and parsing, with the `TemplateHost` trait (default name, create, close).
- `guide`, `community_page`, `tag_popout`: the Server Guide page, the Channels & Roles page and the server tag popout, behind the `GuideHost` trait (navigation, popout slot, own profile column).
- `onboarding_data.rs`: onboarding steps, permissions and limits.
- `tag_colors.rs`: server tag color picker (HSV maths and layout).
- `view_as`: the View as role banner and its role list, behind `ViewAsHost`.

Depends on phoenix-api, phoenix-backend, phoenix-chat-ui, phoenix-home-ui, phoenix-i18n, phoenix-media, phoenix-model, phoenix-modals-ui, phoenix-nav-ui, phoenix-text, phoenix-theme, phoenix-ui-kit, phoenix-voice. Used by phoenix-app, which implements the host traits.

Test: `cargo test -p phoenix-server-pages-ui`.

`pages.rs`: `prepare` (input and textarea creation), `open_sub` (deep link routing), `content`, `notice`, `modal` and `escape`, all generic over `Host`. The app keeps the `Host` impl and a non-generic `open_sub` for the shots example.
