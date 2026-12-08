# Stream Grabber

Desktop-приложение для постановки видео на загрузку и управления очередью.
Стек: Tauri v2, Rust, React и TypeScript; загрузки выполняются через `yt-dlp`.

## Состояние платформ

- Linux x86_64: Debian-пакет `.deb`.
- Windows x86_64: MSI installer.
- macOS arm64: DMG installer (GitHub-hosted `macos-15` runner).

Windows/macOS installers сейчас публикуются только как unsigned prerelease.
Для стабильного распространения нужны Authenticode signing на Windows и Apple
code signing/notarization на macOS.

## Требования

- Node.js версии из `.nvmrc`.
- Rust toolchain из `rust-toolchain.toml`.
- Системные зависимости Tauri для текущей ОС; для Linux см. [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/).

## Разработка и проверки

```sh
npm ci
npm run dev
```

Основные проверки:

```sh
npm run typecheck
npm test
npm run test:ui-e2e
npm run build
cargo fmt --all --manifest-path src-tauri/Cargo.toml -- --check
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo deny --manifest-path src-tauri/Cargo.toml --locked check advisories
```

Native desktop acceptance tests запускаются на Linux при установленном
`tauri-driver` и соответствующем WebKit WebDriver:

```sh
npm run test:tauri-e2e
```

## Сборка установщика

Собирать нужно на целевой ОС:

```sh
npm run tauri build -- --bundles deb -- --locked  # Linux
npm run tauri build -- --bundles msi -- --locked  # Windows
npm run tauri build -- --bundles dmg -- --locked  # macOS
```

Артефакты создаются в `src-tauri/target/release/bundle/`. CI запускает native
package smoke checks для каждой целевой ОС. Tag workflow публикует unsigned
prerelease с SHA-256 checksums; версия тега должна совпадать с версиями в
`src-tauri/tauri.conf.json` и `src-tauri/Cargo.toml`.

Live smoke-тест не запускается в обычном CI. Он доступен вручную через GitHub
Actions и требует repository secret `LIVE_SMOKE_URL`.
