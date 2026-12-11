# AppImage catalog (appimage.github.io)

Submission: https://github.com/AppImage/appimage.github.io/pull/12949

## Data file name

The catalog bot derives the expected name from the `Name=` key of the bundled
`.desktop` file (`packaging/linux/discord-phoenix.desktop`): `Name=Discord Phoenix`.
The data file in the catalog PR must therefore be `data/Discord_Phoenix`
(currently `data/Project_Phoenix`), containing the release URL:

```
https://github.com/clem-pnt/project-phoenix
```

## Bundled libraries

`packaging/linux/bundle-libs.sh` copies into `usr/lib` of the AppDir every
shared library the binary needs (ldd, recursively) plus the ones it opens with
`dlopen`: `libwayland-client.so.0`, `libwayland-egl.so.1`,
`libwayland-cursor.so.0`, `libxkbcommon.so.0`, `libxkbcommon-x11.so.0`,
`libxcb.so.1`, `libxcb-xkb.so.1`. Result on Ubuntu 22.04 runners: libxkbcommon,
libxkbcommon-x11, libxcb, libxcb-xkb, libXau, libXdmcp, libopus, libasound,
libwayland-client/egl/cursor, libffi.

Never bundled (driver or base system): glibc (libc, libm, libdl, libpthread,
librt, ld-linux), libgcc_s, libstdc++, libGL/libGLX/libEGL/libGLdispatch,
libvulkan, libgbm, libdrm, libX11. The binary and bundled libraries get an
`$ORIGIN` RPATH (patchelf) and AppRun also prepends `usr/lib` to
`LD_LIBRARY_PATH` so dlopen finds the bundled copies.

The binary is built on Ubuntu 22.04, so it requires glibc >= 2.35. The bot
reports this as information only.

## Offline start

Without network the login screen opens and stays open: gateway and remote auth
failures are logged as warnings and never end the process.

## Local check

```
packaging/linux/package.sh <version> target/release/discord-phoenix dist
Xvfb :87 & until xdpyinfo -display :87 >/dev/null 2>&1; do sleep 0.2; done
env -i PATH=/usr/bin:/bin HOME=$(mktemp -d) DISPLAY=:87 APPIMAGE_EXTRACT_AND_RUN=1 \
  bwrap --dev-bind / / --unshare-net --ro-bind /dev/null /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0.0.0 \
  dist/discord-phoenix-<version>-x86_64.AppImage
xwininfo -display :87 -root -tree | grep "Discord Phoenix"
```
