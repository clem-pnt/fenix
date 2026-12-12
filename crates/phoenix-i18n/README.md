# phoenix-i18n

Translations and formatting: the `t!()` macro, message catalogs, embedded English and French catalogs and date/number formatting.

## Contents

`lib.rs`, `languages.rs`, `intl.rs`, `../phoenix-app/locales/{en,fr}.yml`.

## Dependencies

- Uses: `phoenix-base`.
- Used by: `phoenix-app`, `phoenix-backend`, `phoenix-chat-ui`, `phoenix-discord`, `phoenix-home-ui`, `phoenix-login-ui`, `phoenix-mock`, `phoenix-modals-ui`, `phoenix-model`, `phoenix-pickers-ui`, `phoenix-profile-ui`, `phoenix-search-ui`, `phoenix-settings-ui`, `phoenix-text`, `phoenix-theme`, `phoenix-ui-kit`, `phoenix-voice-ui`.

## Arabic and right-to-left

Arabic (`ar`) shipped in 0.1.0-beta.3.2. Discord's client has no Arabic catalog, so the strings come from the project's own `phoenix-app/locales/ar.yml`, with English as the fallback for missing keys. `intl.txt` gives `ar` its six CLDR plural forms and `dir rtl`; `is_rtl()` exposes that to the views, which right-align text and reorder mixed lines through `phoenix-ui-kit::bidi`. The window layout is not mirrored. `PHOENIX_LOCALE=ar` forces the language, for example in demo renders. Plan and glossary: `docs/I18N_ARABIC.md`, `docs/i18n/ar_glossary.md`.

## Timestamps

`stamps.rs` formats message times (`format_time_full`, `format_time_short`, `format_day`) and reads `PHX_FIXED_NOW` through `fixed_now`, which the mock backend reuses.

## Testing

Has unit tests next to the code. Builds and tests go through the integrator (`phoenix-submit`), not a local cargo run. The crate's own tests are `cargo test -p phoenix-i18n`.

## Owner zone

i18n. Architecture overview: [docs/ARCHITECTURE.md](../../docs/ARCHITECTURE.md).
