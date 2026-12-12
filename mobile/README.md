# Fenix mobile (Android)

Client Android de Fenix, en Rust : rendu Skia, NativeActivity, aucune vue Android hormis l'appareil photo, la galerie et le lecteur.
Il se connecte à une instance Fenix (`crates/fenix-server`) avec le même protocole que le client de bureau.

- `crates/phx-model` : types de l'API.
- `crates/phx-core` : réseau (REST et gateway sur un thread tokio) et état (`store`).
- `crates/phx-ui` : interface, dessinée à la main avec Skia.
- `crates/phx-android` : NativeActivity, EGL, clavier et ponts JNI.
- `crates/phx-desktop` : captures headless pour les tests : `phx-desktop shot servers+chat0 out.png --host fenix:http://127.0.0.1:8080 --token-file jeton`.

APK : `tools/build-apk.sh` (cargo-ndk, aapt2, d8, apksigner ; pas de Gradle).

Le client ne parle qu'à une instance Fenix (API, passerelle et médias servis par l'instance).
Ressources libres uniquement : police Inter, icônes Material Design Icons, emojis Twemoji. Voir `assets/NOTICE.md`.
`tools/check-no-discord.sh` vérifie qu'aucune référence à l'ancien service ne revient dans `crates/` et `assets/`.
