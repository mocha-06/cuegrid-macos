# CueGrid 現行設計書

対象は CueGrid 0.1.0 の現行コード。Macアプリの操作デッキと設定画面、iPad・iPhoneのSafari向け操作画面、Mac上のアプリ起動と会議マイク操作を扱う。利用手順は [README](README.md)、機能範囲と拡張予定は [仕様書](SPEC.md) を参照する。

## システム構成

```mermaid
flowchart TB
    Safari["iPad・iPhoneのSafari<br/>Leptos / WebAssembly"]

    subgraph Mac["ホストMac"]
        subgraph Runtime["CueGrid.appのプロセス"]
            MacUI["Tauri WebView<br/>デッキ・設定"]
            IPC["Tauriコマンド<br/>src/desktop.rs"]
            Web["Axum<br/>Web資産の配信・JSON API"]
            Host["共通ホスト<br/>デッキ・認証・操作の直列化"]
            Sessions["セッション管理<br/>src/sessions.rs"]
            Native["macOS連携<br/>src/macos.rs"]
        end

        Config[("deck.toml<br/>ボタン・接続設定")]
        SessionFile[("deck.sessions.toml<br/>トークンのハッシュ・有効期限")]
        Apps["登録済みのアプリ<br/>Zoom・Teams・Chrome上のMeet"]
    end

    Safari -->|"同じWi-FiでHTTPS<br/>ペアリング・デッキ操作"| Web
    MacUI -->|"ローカルIPC<br/>デッキ操作・設定・端末管理"| IPC
    IPC --> Host
    Web --> Host
    Host <-->|起動時に読込・GUI保存時に更新| Config
    Host --> Sessions
    Sessions <--> SessionFile
    Host --> Native
    Native -->|起動・アイコン取得・マイク操作| Apps
```

Macアプリは同じプロセス内でTauriとAxumを起動し、両方が同一のホスト状態を使う。Macアプリ内の操作はTauriのローカルIPCで処理するため、端末ペアリングは不要。SafariではMacから同じLeptosのWebAssembly画面を取得し、ペアリング済みのセッションで操作する。ターミナル版はAxumと共通のホスト処理を起動する。

| 利用場所 | 操作できること |
| --- | --- |
| MacのCueGridアプリ | デッキ操作、アプリ選択、ボタンの追加・名前変更・並べ替え・削除、アイコン選択、ペアリング管理 |
| iPad・iPhoneのSafari | ペアリング、デッキ操作、現在のマイク状態とアイコンの表示 |
| ターミナル版 | TOMLでデッキを設定、標準入力の `pair` と `revoke` で端末を管理、ブラウザーへ画面とAPIを配信 |

## コードの場所

| 何を変更したいか | 実装ファイル | 主な責務 |
| --- | --- | --- |
| ヘッダー、右上の歯車、デッキ、操作結果 | [web/src/main.rs](web/src/main.rs) | `Deck` が画面と接続状態を管理し、`Tile` がボタン操作を送る |
| ボタン編集、アイコンの選択肢、ペアリング画面 | [web/src/settings.rs](web/src/settings.rs)、[web/src/icons.rs](web/src/icons.rs) | `Settings` が編集内容と保存を管理し、`ButtonRow` が行ごとの編集を担当する。`IconMark` と `DeckIcon` がアイコンを描画する |
| 色、サイズ、配置、画面幅への対応 | [web/style.css](web/style.css)、[web/index.html](web/index.html) | ボタンの見た目、状態色、ヘッダーとデッキのレイアウト |
| WebViewとRustの受け渡し | [web/src/native.rs](web/src/native.rs)、[src/desktop.rs](src/desktop.rs) | `window.__TAURI__.core.invoke` のブリッジとTauriコマンド |
| デッキの読込・保存、API、端末認証 | [src/host.rs](src/host.rs) | `Host`、`current_deck`、`execute_button`、`save_buttons`、`button_icon`、`serve` |
| アプリの検索・起動、画像取得 | [src/macos.rs](src/macos.rs) | `installed_apps`、`launch`、`app_icon` |
| Zoom・Teams・Meetのマイク判定と操作 | [src/macos.rs](src/macos.rs) | `locate`、`locate_controls`、`mute_state`、`toggle`、`send_teams_mute_shortcut` |
| 設定項目や操作種別の追加 | [shared/src/lib.rs](shared/src/lib.rs)、[deck.example.toml](deck.example.toml) | 設定用 `ConfiguredButton`、画面用 `Button`、`Action`、`Status`、`ButtonIcon` と設定例 |
| 起動時処理、アプリ名とバンドル | [src/desktop_main.rs](src/desktop_main.rs)、[src/main.rs](src/main.rs)、[tauri.conf.json](tauri.conf.json)、[desktop/Info.plist](desktop/Info.plist)、[desktop/build-app.sh](desktop/build-app.sh) | Mac版とターミナル版の入口、ウインドウ設定、アプリの組み立てと署名 |

## 操作の流れ

1. `Deck` が起動時と約4秒ごとにデッキを取得する。Macアプリは `desktop_deck`、Safariは `GET /api/deck` を使う。
2. `current_deck` が設定順にボタンを返す。アプリ起動は `ready`、会議ボタンは実際の画面を調べて `live`、`muted`、または理由付きの `unavailable` にする。
3. ボタンを押すと画面がボタンIDと、会議操作の場合は表示中のミュート状態 `expected_muted` を送る。Macアプリは `desktop_run`、Safariは `POST /api/buttons/{id}` を使う。IPCの引数名では `expectedMuted` になる。
4. `execute_button` が操作を直列化し、設定から対象を解決する。アプリ起動は `/usr/bin/open -b` に登録済みのバンドルIDを渡す。会議操作は、送信時の状態とMac側で読み直した状態が一致した場合に実行する。
5. マイク操作のあとに `toggle` が会議画面を再確認する。変化を確認できたら成功を表示し、確認できなければエラーを表示する。画面は操作後にもデッキを再取得する。

画面は取得・実行中の重複操作を抑止する。接続エラーでは切断画面、デッキ取得時の `401` ではペアリング画面を表示する。ホストではデッキの状態取得とアクション実行が同じ非同期ミューテックスを使う。macOSの処理やTOMLの保存はブロッキング処理用のワーカーで実行する。

## 会議アプリとの連携

| 対象 | 対象の特定と状態取得 | 切り替え |
| --- | --- | --- |
| Zoom Macアプリ | `us.zoom.xos` の会議ウインドウ `zm.meeting.window.main` を特定。マイクと退出のコントロールを探す。ツールバーから判定できない場合は、有効な本人用メニュー項目 `onMuteAudio:` も調べる | 見つけた要素にアクセシビリティの `AXPress` を送る |
| Microsoft Teams Macアプリ | `com.microsoft.teams2` のフォーカス中またはメインのウインドウで、マイクと退出のコントロールを探す | 会議ウインドウを前面に出し、対象プロセス・ウインドウ・現在の状態を確認してから、Core Graphicsで `⌘⇧M` をTeamsのプロセスに送る |
| Google Meet | Google Chromeの選択中のページから、`https://meet.google.com/` の会議コード付きトップレベルページを特定。ページ内のマイクと退出のコントロールを探す | そのページで見つけたマイクボタンに `AXPress` を送る |

会議判定にはmacOSのアクセシビリティ許可が必要。対象の会議画面やマイクを一意に判定できなければ、そのボタンは無効になる。日本語と英語の既知のアクセシビリティラベルを判定に使うため、アプリ更新後の調査では `locate_controls` と `mute_state` を確認する。Teamsではキーイベントを送信できる権限も事前に確認する。

## 設定とアイコン

- **保存先**はMacアプリが `~/Library/Application Support/local.macdeck.desktop/deck.toml`、ターミナル版が既定で起動ディレクトリの `deck.toml`。Macアプリは初回起動時に同梱の例を使う。初回に `MAC_DECK_IMPORT` を指定すると既存のTOMLを取り込める。
- **ボタン設定**は `[[buttons]]` の順序で表示する。各項目は一意な `id`、表示名の `label`、`action` と任意の `icon` を持つ。アクションは `launch` と `meeting`。アイコンを省略すると `auto` になり、旧設定も読み込める。
- **編集と保存**では、設定画面の下書きを `desktop_save` に渡す。ホストは入力を検証し、同じディレクトリに書き出した一時ファイルでTOMLを置き換える。保存成功後にメモリ上のデッキを更新し、他端末は次の取得で反映する。ネットワーク設定をTOMLで変更した場合はホストを再起動する。
- **自動アイコン**は、アプリ起動ボタンではAppKitで取得したPNGを使う。表示側はアイコンをデッキとは別に要求し、ホストは生成した画像をバンドルIDごとにメモリに保持する。画像が取得できないときは汎用のアプリマークを表示する。会議ボタンはマイクマークと状態表示を使い、ミュート中は斜線を重ねる。固定のアイコンも設定画面から選べる。

## Wi-Fi APIとTauriコマンド

ブラウザー用APIはペアリングに成功するとセッションCookieを発行する。コードは10桁、5分間有効、最大5回の試行で1回だけ使える。セッションは最大7日間、同じ接続先でホストを再起動しても使える。「全端末の登録を解除」は保存済みセッションと発行済みコードを失効させる。Cookieは `HttpOnly` と `SameSite=Strict` を使い、HTTPS時は `Secure` も付ける。外部端末向けの待ち受けにはHTTPS設定が必要で、既定のHTTP待ち受けはループバックに限る。

[src/sessions.rs](src/sessions.rs) は、設定ファイルと同じディレクトリの `deck.sessions.toml` に接続先、トークンのハッシュ、有効期限を保存する。更新はロックで直列化し、一時ファイルで原子的に置き換える。ペアリングコードはメモリに保持する。

| HTTP API | 入出力と確認 |
| --- | --- |
| `POST /api/pair` | `{"code":"…"}` を受け取る。設定の `origin` とリクエストの `Origin` が一致し、コードが有効なら `204` とCookieを返す |
| `GET /api/deck` | 有効なCookieで `Button[]` を返す |
| `GET /api/buttons/{id}/icon` | 有効なCookieで、対象の自動アプリアイコンをPNGのデータURLとして返す。対象画像がなければ `null` |
| `POST /api/buttons/{id}` | 有効なCookieと一致する `Origin` が必要。必要に応じて `expected_muted` を受け取り、実行結果を `Report` で返す |

Tauri側では `desktop_deck`、`desktop_icon`、`desktop_run` が操作画面を担当する。設定画面は `desktop_settings`、`desktop_apps`、`desktop_save`、`desktop_pair`、`desktop_revoke` を呼び出す。ペアリング済みのSafariにはデッキ編集や端末登録解除用のAPIを公開していない。

Macアプリのローカルメインウインドウは[権限設定](capabilities/main.json)に列挙したコマンドだけを呼べる。WebViewの遷移先はアプリ内のデッキに限り、Safariに配信するHTMLでは同一オリジンの資産と、内容のハッシュが一致するWebAssembly起動スクリプトを許可する。利用条件と権限の説明は[セキュリティ方針](SECURITY.md)を参照する。

## ビルドと確認

- `sh desktop/build-app.sh` でTrunkがリリース用のWebAssemblyとCSSを生成し、Cargoが `desktop` 機能付きのMac実行ファイルをビルドする。Web資産をTauriに組み込み、Axum配信用としても `CueGrid.app/Contents/Resources/web` に配置する。
- Safariには、内容のハッシュがファイル名に入ったWebAssembly・JavaScript・CSSの再利用を許可する。HTMLは再検証させ、ペアリングやデッキ状態を返すAPIには `no-store` を指定する。
- スクリプトは新しいバンドルを一時ディレクトリで用意して署名を検証し、`target/bundle/CueGrid.app` に配置する。ローカル署名の都合で更新後に再許可が必要な場合は、[READMEの手順](README.md#会議のミュート)を使う。
- `cargo test --offline --locked --workspace --features desktop` は会議ラベル、MeetのURL判定、ボタンの並べ替え・アイコン保存と再読込を検証する。ペアリング、認証、PNG配信は開発時にローカルHTTP・HTTPSで確認している。
- 実際の会議では、ホストMacで各サービスのボタンにマイク状態が出ることと、CueGridで押したときに会議側の表示も切り替わることをそれぞれ確認する。iPad・iPhoneの実機接続と操作は、この設計書の作成時点で未検証。
