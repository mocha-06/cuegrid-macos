# CueGrid

CueGridは、Macのアプリを起動したり、会議のマイクを操作したりするボタンデッキ。Macでは専用アプリ、iPad・iPhoneでは同じWi-Fi上のSafariから操作する。[仕様](SPEC.md) · [現行設計と実装箇所](DESIGN.md)

## アーキテクチャ

```mermaid
flowchart TB
    Desktop["Macアプリ<br/>デッキ・設定"]
    Mobile["iPad・iPhoneのSafari<br/>デッキ"]
    Host["Mac上のCueGridホスト<br/>Rust"]
    Launch["登録済みのMacアプリを起動"]
    Meeting["Zoom・Teams・Google Meet<br/>マイク状態の取得・切り替え"]

    Desktop -->|"Tauri IPC"| Host
    Mobile -->|"同じWi-FiでHTTPS<br/>ペアリング済みセッション"| Host
    Host --> Launch
    Host --> Meeting
```

両画面はLeptos（Rust / WebAssembly）で実装しています。ボタン操作はMac上の共通ホストが処理します。[プロセス境界と実装ファイル](DESIGN.md#システム構成)

## Macアプリ

ビルド済みの `target/bundle/CueGrid.app` をFinderから開く。デッキはアプリ内で開き、Mac自身の操作にペアリングは不要。右上の歯車で設定を開き、ボタンを追加・編集・並べ替えて保存する。iPad・iPhone用のペアリングコードもここから発行できる。

デッキではボタンのアイコンを押して操作する。「自動」ではMacアプリのアイコンや会議のマイクアイコンが表示される。「設定」で各ボタンの「アイコン」から別の記号を選び、「保存」で反映する。接続したiPad・iPhoneにも同じアイコンが表示される。

ソースからビルドするには、Rust、`wasm32-unknown-unknown` ターゲット、Trunkを用意して以下を実行する。

```sh
sh desktop/build-app.sh
```

設定の保存先は `~/Library/Application Support/local.macdeck.desktop/deck.toml`。Wi-Fi用の接続先・証明書はこのファイルを編集してMacアプリを再起動する。既存のTOMLを使い始める場合は、Macアプリの初回起動時に環境変数 `MAC_DECK_IMPORT` で設定ファイルを指定できる。

## ターミナル版で起動する

Rust、`wasm32-unknown-unknown` ターゲット、Trunkが必要。

```sh
rustup target add wasm32-unknown-unknown
(cd web && trunk --skip-version-check build --release --locked)
cp -n deck.example.toml deck.toml
cargo run --locked
```

1. Macで `http://127.0.0.1:8443` を開き、ターミナルに出た10桁のコードを入力する。
2. 端末を追加するには、ホストを実行しているターミナルに `pair` を入力する。コードは5分間、1回だけ使える。
3. `revoke` で全端末の登録を解除する。ペアリングはホストの再起動後も最大7日間有効。

TOMLの `[[buttons]]` の順序が画面の並び順になる。任意のMacアプリを登録するときは、ボタンID・表示名・バンドルIDを設定してホストを再起動する。

## 会議のミュート

macOSの「システム設定 → プライバシーとセキュリティ」で「デバイスの制御とデータへのアクセス」または「アクセシビリティ」を開き、CueGridを許可する。項目名はmacOSのバージョンによって異なる。一覧にCueGridがなければ「＋」で `CueGrid.app` を追加する。[macOS 27での項目名の変更](https://community.teamviewer.com/English/discussion/151697/changes-in-mobile-device-management-mdm-on-macos-27-affecting-teamviewer)

ローカルビルドの更新後に許可を求められたら、CueGridを終了し、許可一覧のCueGridを「−」で取り除く。「＋」で更新後の `target/bundle/CueGrid.app` を追加してオンにし、同じファイルを開き直す。[Appleのコード署名の解説](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements)

ターミナル版ではホストを起動するターミナルまたはホスト自体を許可する。ZoomとTeamsはMacアプリの会議ウインドウを選ぶ。Google MeetはChromeで会議タブを選ぶ。

会議中の退出ボタンとマイクボタンを認識できると、マイクの状態が表示される。アプリの表示言語やバージョンによって認識できない場合がある。状態が確認できない場合はボタンが無効になる。会議への接続とマイクの切り替えは、各アプリのテスト会議で確認する。

Teamsのマイクを切り替えるときは、CueGridが会議ウインドウを前面に出し、`⌘⇧M` を送ってから状態を読み直す。[Teamsのショートカット](https://support.microsoft.com/en-us/teams/personal/get-started/use-keyboard-shortcuts-in-microsoft-teams-personal)

## iPad・iPhoneから使う

Macと同じWi-Fiに接続する。開発用のHTTPS証明書を発行する場合は、[mkcert](https://github.com/FiloSottile/mkcert)を用意する。`deck.toml` があるディレクトリで以下を実行する。`192.0.2.20` は文書用アドレスなので、証明書のコマンドと設定例の両方でMacの実際のLANアドレスに置き換える。[RFC 5737](https://www.rfc-editor.org/rfc/rfc5737)

```sh
mkdir -p tls
mkcert -cert-file tls/deck.pem -key-file tls/deck-key.pem 192.0.2.20
```

Macアプリの「設定」に表示される `deck.toml` の先頭で、待ち受け・ブラウザーの接続先・証明書を設定する。ターミナル版ではプロジェクト直下の `deck.toml` を使う。証明書の相対パスは設定ファイルがあるディレクトリを基準にする。

```toml
listen = "0.0.0.0:8443"
origin = "https://192.0.2.20:8443"

[tls]
cert = "tls/deck.pem"
key = "tls/deck-key.pem"
```

`mkcert -CAROOT` が示すディレクトリから、公開のルート証明書 `rootCA.pem` をiPad・iPhoneに転送する。サーバー鍵とルートCAの秘密鍵はMacに保管する。端末でプロファイルをインストールし、証明書信頼設定でルート証明書を信頼する。[Appleの手順](https://support.apple.com/ja-jp/102390)

CueGridを起動し直し、Safariから `origin` に指定したURLを開く。Macアプリの「設定 → 端末のペアリング」で端末ごとにコードを発行して入力する。ターミナル版では `pair` で発行する。

iPhoneを横向きにすると、余白とボタンの高さを抑えたデッキに切り替わる。列数は表示幅とボタン数に合わせて変わる。

一度登録すると、同じSafariから同じURLに接続する場合は、CueGridを再起動しても最大7日間はコードの再入力が不要。期限切れ、Safariのサイトデータ削除、または登録解除後は、もう一度ペアリングする。

## セキュリティと依存ライブラリ

CueGridは信頼できるLANでの利用を想定しています。Wi-Fi接続を有効にした場合、ペアリング済み端末はMac上で登録した操作を実行できます。権限、証明書の管理、問題の報告先は[セキュリティ方針](SECURITY.md)、依存ライブラリのライセンスは[第三者依存関係](THIRD_PARTY.md)を参照してください。

## 開発時の確認

```sh
cargo test --workspace --locked --features desktop
cargo fmt --all --check
```
