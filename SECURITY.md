# CueGrid のセキュリティ

## 利用範囲とmacOSの権限

CueGridは、個人のMacを手元のiPhone・iPadから操作するためのポートフォリオ用アプリです。既定ではMac内のループバックだけで待ち受けます。Wi-Fi接続を有効にする場合は、自分が管理する端末と信頼できるLANで使用してください。公開インターネットへのポート転送や公開トンネルでの運用は避けてください。

macOSの「アクセシビリティ」または「デバイスの制御とデータへのアクセス」は、アプリが他のアプリのUIを読み取り、操作するための広い権限です。CueGridはこの権限で、会議ウインドウのマイク状態を読み取り、Zoom・Teams・Google Meetのマイク操作を行います。Teamsでは確認した会議ウインドウを前面に出してキーボードショートカットを送ります。使用を終えた場合は、macOSのシステム設定からCueGridの許可を解除できます。

## ペアリングとデータ

- LAN接続にはHTTPSとペアリングが必要です。10桁のコードの有効期限は5分間で、最大5回試行でき、成功時に消費されます。ペアリングや操作要求の `Origin` をMacの設定と照合します。
- セッションは最大7日間有効です。端末を紛失した場合や共有端末で使った場合は、Macの設定から「全端末の登録を解除」を実行してください。ホストにはセッショントークンのハッシュを保存します。ブラウザーには `HttpOnly`、`SameSite=Strict` と、HTTPS時は `Secure` のCookieを設定します。
- 登録済み端末が操作できる範囲は、Macで登録したボタンです。リクエストから受け取るのは登録済みのボタンIDとマイク状態の確認値です。アプリの起動先はMac側で設定したバンドルIDから解決します。
- Web画面は同じホストの資産と、ビルド時に生成したWebAssembly起動スクリプトを許可します。Macアプリ内の操作コマンドはローカルのメインウインドウに限定しています。
- `mkcert` を使う場合、iPhone・iPadへ移すのは自分のMacで作った公開ルート証明書だけです。証明書の信頼設定は端末管理者が行い、不要になったら端末から削除できます。サーバー鍵とルートCAの秘密鍵はMacに保管してください。[mkcertの注意事項](https://github.com/FiloSottile/mkcert#installation) · [Appleの証明書信頼設定](https://support.apple.com/ja-jp/102390)

## 問題の報告

悪用につながり得る問題は、リポジトリの **Security → Report a vulnerability** が利用できる場合、そこから非公開で報告してください。報告には対象バージョン、OS、影響、発生条件を含めてください。証明書の秘密鍵、Cookie、ペアリングコード、会議リンクは添付から除いてください。[GitHubの非公開報告ガイド](https://docs.github.com/en/code-security/security-advisories/working-with-repository-security-advisories/privately-reporting-a-security-vulnerability)
