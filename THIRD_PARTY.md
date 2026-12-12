# CueGrid の第三者依存関係

以下は `Cargo.lock` と、2026年12月12日に `cargo metadata --offline --locked --format-version 1 --features desktop` が返した直接依存のライセンス宣言。実際の条件と著作権表示は、各バージョンの公開ソースにあるライセンスファイルを参照する。

| ライブラリ | 固定バージョン | ライセンス宣言 | 用途 |
| --- | --- | --- | --- |
| [axum](https://crates.io/crates/axum/0.8.9) | `0.8.9` | `MIT` | Macホスト |
| [axum-server](https://crates.io/crates/axum-server/0.8.0) | `0.8.0` | `MIT` | Macホスト |
| [base64](https://crates.io/crates/base64/0.22.1) | `0.22.1` | `MIT OR Apache-2.0` | Macホスト |
| [core-foundation](https://crates.io/crates/core-foundation/0.10.1) | `0.10.1` | `MIT OR Apache-2.0` | Macホスト |
| [gloo-net](https://crates.io/crates/gloo-net/0.6.0) | `0.6.0` | `MIT OR Apache-2.0` | 画面 |
| [js-sys](https://crates.io/crates/js-sys/0.3.107) | `0.3.107` | `MIT OR Apache-2.0` | 画面 |
| [leptos](https://crates.io/crates/leptos/0.8.23) | `0.8.23` | `MIT` | 画面 |
| [objc2](https://crates.io/crates/objc2/0.6.5) | `0.6.5` | `MIT` | Macホスト |
| [objc2-app-kit](https://crates.io/crates/objc2-app-kit/0.3.2) | `0.3.2` | `Zlib OR Apache-2.0 OR MIT` | Macホスト |
| [objc2-foundation](https://crates.io/crates/objc2-foundation/0.3.2) | `0.3.2` | `MIT` | Macホスト |
| [plist](https://crates.io/crates/plist/1.10.5) | `1.10.5` | `MIT` | Macホスト |
| [rand](https://crates.io/crates/rand/0.9.5) | `0.9.5` | `MIT OR Apache-2.0` | Macホスト |
| [rustls](https://crates.io/crates/rustls/0.23.49) | `0.23.49` | `Apache-2.0 OR ISC OR MIT` | Macホスト |
| [serde](https://crates.io/crates/serde/1.0.230) | `1.0.230` | `MIT OR Apache-2.0` | Macホスト・共通データ型・画面 |
| [serde-wasm-bindgen](https://crates.io/crates/serde-wasm-bindgen/0.6.5) | `0.6.5` | `MIT` | 画面 |
| [sha2](https://crates.io/crates/sha2/0.10.9) | `0.10.9` | `MIT OR Apache-2.0` | Macホスト |
| [subtle](https://crates.io/crates/subtle/2.6.1) | `2.6.1` | `BSD-3-Clause` | Macホスト |
| [tauri](https://crates.io/crates/tauri/2.13.0) | `2.13.0` | `Apache-2.0 OR MIT` | Macホスト |
| [tauri-build](https://crates.io/crates/tauri-build/2.8.0) | `2.8.0` | `Apache-2.0 OR MIT` | Macホスト |
| [tempfile](https://crates.io/crates/tempfile/3.27.0) | `3.27.0` | `MIT OR Apache-2.0` | Macホスト |
| [tokio](https://crates.io/crates/tokio/1.54.2) | `1.54.2` | `MIT` | Macホスト |
| [toml](https://crates.io/crates/toml/0.9.12+spec-1.1.0) | `0.9.12+spec-1.1.0` | `MIT OR Apache-2.0` | Macホスト |
| [tower-http](https://crates.io/crates/tower-http/0.6.11) | `0.6.11` | `MIT` | Macホスト |
| [url](https://crates.io/crates/url/2.5.9) | `2.5.9` | `MIT OR Apache-2.0` | Macホスト |
| [wasm-bindgen](https://crates.io/crates/wasm-bindgen/0.2.130) | `0.2.130` | `MIT OR Apache-2.0` | 画面 |
| [wasm-bindgen-futures](https://crates.io/crates/wasm-bindgen-futures/0.4.80) | `0.4.80` | `MIT OR Apache-2.0` | 画面 |

## 推移依存と配布物

- `Cargo.lock` には間接依存と別プラットフォーム向けのパッケージも含まれる。たとえば `option-ext` と `cssparser` 系には MPL-2.0 の宣言がある。
- この表はソースを公開する際の参照一覧。ビルド済みの `.app` やWebAssemblyを配布する場合は、配布物に含まれる実際の依存を対象に、著作権表示・ライセンス本文・必要なソース入手方法を同梱物やリリース文書に記載する。MPL-2.0対象コードを実行形式で配布する場合は、その対象コードのソースの入手方法も案内する。[MozillaのMPL 2.0 FAQ](https://www.mozilla.org/en-US/MPL/2.0/FAQ/)
- デッキ上で自動表示するアプリアイコンは、利用者のMacにインストールされているアプリから実行時に取得する。リポジトリの `icons/` はCueGrid自身のアイコン。Zoom、Microsoft Teams、Google Meet、Stream Deckは対応先や参考製品を示す名称。
- この一覧は依存ライブラリの情報。CueGrid自身の利用・改変・再配布条件は、権利者が選んだリポジトリのライセンスに従う。[GitHubのライセンスガイド](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository)

## 既知の脆弱性の照合

2026年12月12日に `Cargo.lock` を `cargo audit` 0.23.0 とRustSecデータベースの[当時のスナップショット](https://github.com/RustSec/advisory-db/tree/9af89d8dc6de67777f9d58b78106c8add835ea2b)で照合した。既知の脆弱性の報告は0件。保守終了の警告は2件で、`chrono` 0.4.46 はロックファイル上、`paste` 1.0.15 はLeptos系のビルド用proc macroとして検出された。依存更新時は `cargo audit` で再照合できる。[chronoの警告](https://rustsec.org/advisories/RUSTSEC-2026-0543.html) · [pasteの警告](https://rustsec.org/advisories/RUSTSEC-2024-0436.html) · [cargo-audit](https://github.com/rustsec/rustsec/tree/main/cargo-audit)
