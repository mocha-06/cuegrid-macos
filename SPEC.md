# CueGrid 仕様書

実装の構成・処理経路・ファイル一覧は[現行設計書](DESIGN.md)を参照する。

## 初版

MacではCueGridアプリを開いて操作する。iPad・iPhoneは同じWi-Fi上のSafariからMacに接続する。ブラウザーのボタン画面は端末の幅と向きに合わせて列数を変える。開発用のターミナル版はMacのブラウザーからも使える。

| 機能 | 動作 |
| --- | --- |
| アプリ登録 | Macアプリの「設定」でインストール済みアプリを選び、ボタンを追加・編集・並べ替えて保存する。ターミナル版ではTOMLで設定する。 |
| アプリ起動 | タップしたら登録したアプリを起動する。起動済みの場合は前面に出す。アプリが見つからない場合は画面に表示する。 |
| 会議のミュート | ZoomとTeamsのMacアプリ、およびChromeのGoogle Meetを対象に、会議内のマイクを操作する。 |
| 状態表示 | 会議アプリからマイクの状態を読み取れた場合に表示する。会議画面や状態が確認できない場合は操作を無効にする。再接続時はMacから状態を取得する。 |
| 端末登録 | Macで発行した期限付きのコードを端末で入力する。Macから登録を解除できる。 |

ZoomとTeamsはMacの会議ウインドウ、Google MeetはChromeで選択中の会議タブを対象にする。会議内の操作ボタンをmacOSアクセシビリティ経由で探す。検証時には利用中のアプリのバージョンと表示言語を記録する。

## 構成

- 共通の画面はLeptosとRust/WASMで実装する。Macとモバイルで、操作パネル、ボタンの編集画面、アクションのデータ型を共有できる構成にする。
- macOSホストはAxumで画面とAPIを配信する。アプリはバンドルIDで起動し、会議操作はmacOSアクセシビリティAPIを使う。アクセシビリティの許可はMacで行う。
- 操作要求は登録済みボタンのIDで受け付ける。Macが設定から実行する操作を解決し、操作の完了後に会議アプリの状態を読み直す。複数端末からの会議操作はMac側で直列化する。
- MacアプリはTauriで操作パネルと設定画面を提供する。Macを設定と状態の管理元にし、GUIで保存したTOMLをWi-Fiホストと共有する。
- Wi-Fi経由の接続は認証とHTTPSを使う。ペアリングと証明書の設定は[起動・接続手順](README.md)に記載する。

## 拡張順

1. **iPad・iPhoneの専用アプリと編集**。共有のGUIをモバイル画面にも提供する。接続中のMacからアプリ候補を取得し、同じデッキを編集できるようにする。ネイティブ版はTauriを候補とする。
2. **Bluetooth**。ネイティブ版でCore BluetoothによるBLE接続を検証する。操作と状態取得の形式をWi-Fiと共用する。USBは別の接続方式として後続で検討する。
3. **Stream Deckの追加機能**。URL起動とショートカットキーを追加し、ボタンが増えた段階でフォルダ・プロファイルを追加する。複数操作の順次実行は各操作の失敗時の扱いを定義してから追加する。

## 初版の受け入れ条件

- 設定に登録したMacのアプリを、Mac自身とiPad・iPhoneの両方から起動できる。起動済みなら前面に出る。
- Zoom・Teams・Google Meetそれぞれのテスト会議でマイクを切り替えられる。ボタンの表示が会議画面と一致する。会議外やGoogle Meet以外のタブでは操作できない理由が分かる。
- 未登録または登録解除された端末からは操作できない。切断中はボタンが無効になり、再接続後はMacの現在の状態を表示する。

## 参考

- [Elgatoのシステムアクション](https://help.elgato.com/hc/en-us/articles/360028234471-Elgato-Stream-Deck-System-Actions-Hotkey-Open-Website-Multimedia)
- [Elgatoのフォルダ](https://help.elgato.com/hc/en-us/articles/360027957912-Elgato-Stream-Deck-Using-Folders)
- [ElgatoのMulti Actions](https://help.elgato.com/hc/en-us/articles/360027960912-Elgato-Stream-Deck-Multi-Actions)
- [Zoomのショートカット](https://support.zoom.com/hc/en/article?id=zm_kb&sysparm_article=KB0067050)
- [Teamsのショートカット](https://support.microsoft.com/en-us/accessibility/teams/keyboard-shortcuts-for-microsoft-teams)
- [Google Meetのショートカット](https://support.google.com/meet/answer/9298571?hl=ja)
- [AppleのCore Bluetooth](https://developer.apple.com/documentation/corebluetooth)
- [Tauriのフロントエンド構成](https://v2.tauri.app/start/frontend/)
