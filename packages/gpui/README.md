# Catlas GPUI Web Editor

GPUI と WebAssembly を使った地図エディタです。Rust API とルートの Cargo ワークスペースおよび Cargo.lock を共有します。以下のコマンドはリポジトリのルートで実行します。

## ディレクトリ構成

- `crates/` — Rust のエディタ、地図描画、編集ロジック
- `web/` — ブラウザのエントリーポイント、フォント、静的ファイル
- `scripts/` — Wasm と standalone 版のビルド処理、単体テスト
- `scripts/licenses/` — ライセンスページの生成処理、設定、テンプレート、テスト
- `e2e/` — 通常版と standalone 版のブラウザテスト

## 起動

Apple Silicon Mac では Nix で Rust 1.100.1、`wasm32-unknown-unknown` ターゲット、`wasm-bindgen-cli 0.2.130` を揃えます。リポジトリのルートで実行してください。

```sh
nix develop --command vp install
nix develop --command vp run gpui:dev
```

`gpui:dev` は描画速度のため Rust の gpui-release プロファイルで Wasm を生成し、Vite の開発サーバーで配信します。初回のコンパイルには時間がかかります。デバッグ用の最適化なしの Wasm は `vp run gpui:debug` で起動できます。両コマンドは同じ `web/pkg` を更新するため、切り替える際はサーバーを停止してください。

すでに開発シェルに入っている場合は、`flake.lock` の更新後に入り直してください。direnv を使っている場合は `direnv reload` で反映します。古い Rust 1.97.1 では GPUI の `DropGuard` で E0658 が発生します。

Nix を使わず rustup で同じ環境を準備する場合は、以下を実行します。

```sh
rustup toolchain install 1.100.1 --target wasm32-unknown-unknown
export RUSTUP_TOOLCHAIN=1.100.1
cargo install wasm-bindgen-cli --locked --version 0.2.130
vp install
```

### 本番 Wasm のサイズ

`gpui:build` と `gpui:build:standalone` は `gpui-production` プロファイルでコンパイルし、wasm-bindgen の出力を Binaryen の `wasm-opt -Oz` で最適化します。初回は数分かかります。入力 Wasm、最適化ツール、オプションが同じ場合は Cargo の出力ディレクトリにある最適化結果を再利用します。ログには最適化前後のバイト数と、比較用の gzip（レベル9）・Brotli（品質6）のサイズを出力します。配信時の圧縮はサーバー側で設定してください。

アイコンを追加するときは `crates/catlas-ui/src/icons.rs` の一覧に名前と SVG ファイル名を追加します。指定したファイルだけを gpui-kit-assets からビルド時に埋め込みます。

### 地図の位置を共有する

ワールド編集画面の URL には `#ズーム/X/Z` の順で地図の中心位置が入ります。例えば `/worlds/world#17.5/120/-45` を開くと、ズーム 17.5 で X=120、Z=-45 を中心に表示します。移動やズームを終えると URL が更新され、ブラウザの戻るボタンで前のページに戻れます。各値は小数第2位まで記録されます。

### ビルド情報

地図の左バー下にある歯車から Settings → Build を開くと、ビルド番号（Git コミット SHA の先頭8文字）、完全な SHA、ビルド日時（UTC）、エディション（Standard または Standalone）を確認できます。Copy build info で4項目をまとめてコピーできます。

日時と SHA は Vite のビルド時（開発時はサーバー起動時）に確定し、オフラインでも起動中の版の情報を表示します。Git 情報を取得できない場合、ビルド番号と SHA は Unknown になります。

### 表示設定

テーマとタイルグリッドの表示設定は、変更時にブラウザの `localStorage` に自動保存されます。同じオリジンの全ワールドで共通です。初期値はダークテーマ、グリッド非表示です。保存が制限されている場合も、開いている画面では設定を変更できます。

### インストールとオフライン閲覧

通常版と standalone 版の本番ビルドを HTTPS で配信します。Chrome・Edge のインストール操作、または iOS Safari の「共有」→「ホーム画面に追加」で Catlas を追加できます。アプリから一度オンラインで地図を開き、タイルが表示されるまで待ちます。機内モードにしてアプリを閉じ、アイコンから再起動すると、最後のワールドと位置に戻ります。初回は一覧が開きます。共有 URL から開くと指定された地図と位置を優先します。

「Offline」表示中は閲覧専用です。保存済みの背景タイルを移動・拡大縮小できます。見ていない場所やズーム、再検証が必要な画像は空白になることがあります。公開済みの点・線・エリア、認証情報、編集内容はオフライン用に保存しません。再接続したら地図の Reload または一覧の更新ボタンを押してください。

`vite-plugin-pwa` の `injectManifest` で `web/tile-worker.ts` をビルドします。配信ディレクトリ直下の `tile-worker.js` を JavaScript、`manifest.webmanifest` を `application/manifest+json` として配信し、`icons/` も配置してください。Workbox が HTML・JS・Wasm・アイコン等を事前保存します。タイル全体やライセンスページの事前取得は行いません。更新を反映するには開いている Catlas のウィンドウとタブをすべて閉じて開き直します。開発時は localhost または 127.0.0.1 を使います。開発用 Worker はタイルだけを扱います。

Service Worker は公開ワールドの一覧・詳細、`worlds.json` と公開タイル設定を Workbox の `NetworkFirst` で取得し、通信失敗時に Cache Storage から読み込みます。オフライン一覧には設定と画像が残るワールドだけを表示します。`localStorage` に残す地図の復元情報は最後の slug と位置だけです。通常版と standalone 版の配信先ごとに分けて保存します。設定の保存が禁止されている場合や、ブラウザによるデータ削除・容量制限がある場合はオフラインで開けないことがあります。Settings の Cache でタイルを削除すると対応する保存情報も消えます。アプリ本体は残ります。

### タイルキャッシュ

公開タイルは Cookie なしで取得し、ワールドと URL テンプレート別に Cache Storage に保存します。画像と 404 は配信元の `Cache-Control: max-age`、次いで `Expires` に従い、期限後の次回取得時に再検証します。明示的な期限がなければ画像は手動更新、404 は15分です。`no-cache` は再利用時に検証し、`no-store` と `private` は永続保存しません。`must-revalidate` または `no-cache` がある場合、検証が必要な画像は通信失敗時にも再利用しません。ブラウザによるストレージ削除や容量制限を受けます。認証、編集、ベクターデータはキャッシュしません。

地図の Reload は表示範囲を再確認します。ETag がある画像は `If-None-Match` を送信し、304 なら保存済み画像を使います。外部配信では CORS で `ETag`、`Age`、`Date` を公開し、`If-None-Match` を許可してください。配信側 CDN のキャッシュは残ります。

左バー下の歯車（Settings）の Cache ページで画像と 404 の件数を確認し、現在の地図または全地図のタイルを削除できます。削除後の表示は移動・ズームまたは Reload まで維持されます。

### ワールドを開く

- `/` でワールドを選択・作成します。別ターミナルで PostGIS を用意し、既存の設定で `cargo run -p catlas-api` を起動してください。
- `/worlds/world` は slug が world の編集画面です。API が停止中でも地図上でローカル編集できます。
- Rust を変更したら開発サーバーを再起動して Wasm を再生成します。生成した JS と Wasm は必ず同じビルドの組で配信します。

### ワールドの作成

サインイン後、一覧の「Create world」で名前とスラッグを入力します。スラッグを空欄にすると、名前を小文字に変換して空白をハイフンに置き換えます。日本語の名前には英小文字と数字、区切りのハイフンでスラッグを指定してください。

開発サーバーはタイルを配信・転送しません。開発時は別途配信した world.json の URL を使います。

「Config URL」には `/tiles/my-world/world.json` のようなパスか HTTP(S) URL を指定します。既存 world には自動設定されません。移行前に旧 URL を控え、移行後に作成者が `PATCH /api/worlds/{worldSlug}` で `{"configUrl":"/tiles/my-world/world.json"}` を登録してください。未設定なら背景なしで編集できます。

CLI と Paper が出力する設定の例です。

```json
{
  "version": 1,
  "tiles": { "path": "{z}/{x}/{y}.gif", "size": 512, "minZoom": 8, "maxZoom": 17 },
  "bluemap": { "url": "/bluemap", "map": "world" }
}
```

`bluemap` は任意です。API のワールド設定に `bluemapUrl` / `bluemapMap` が登録されている場合は API 側の設定が優先されます。BlueMap が設定されているワールドでは、地図右上で `2D`（タイル）、`3D`（BlueMap の透視投影）、`3D Flat`（BlueMap の正投影）を選べます。BlueMap の両表示は閲覧専用で、地物のオーバーレイを表示します。`3D Flat` では 2D と同じく北を上にして真上から表示します。`3D` に戻ると元の向きと傾きに戻ります。

Settings → Rendering で描画設定を変更できます。設定はブラウザに保存されます。

- **Catlas** — Tile grid をオンにすると、2D 地図にタイルの境界、z/x/y、ワールドの X/Z 座標を表示します。
- **BlueMap** — Tile grid をオンにすると、地形に沿って BlueMap のタイル境界を水色の線で表示します。`3D` と `3D Flat` で、ブロックの詳細を読み込む半径（Block detail）と遠景の地形を読み込む半径（Distant terrain）をブロック単位で指定します。Auto はワールドの設定に従います。実際の範囲はズームやタイル数の上限によって変わります。

画像パスおよび BlueMap の相対 URL は設定ファイルの URL を基準に解決します。配信元が異なる場合は JSON と画像の両方で CORS を許可してください。取得失敗時はマップの更新ボタンで再試行できます。

## 配信と設定

`vp run gpui:build` が出力する `packages/gpui/dist` を HTTPS で配信し、Wasm の MIME タイプを `application/wasm` にします。アプリの各ルートは index.html にフォールバックし、`/api` と `/tiles` は各サービスに転送します。ブラウザは WebGPU を優先し WebGL2 にフォールバックします。URL 末尾の `?webgl` で WebGL2 を指定できます。GPUI の WebPlatform をシングルスレッドで初期化し、ブラウザの日本語フォントを併用します。

| 環境変数              | 既定値と用途                                                      |
| --------------------- | ----------------------------------------------------------------- |
| CATLAS_API_ORIGIN     | 開発用の API 転送先。既定は http://127.0.0.1:3000                 |
| CATLAS_BLUEMAP_ORIGIN | 開発用の `/bluemap` 転送先。既定は https://bluemap.freeserver.pro |

ワールドの X が右、Z が下です。タイル URL の z はズーム、y はワールド Z 方向の符号付きインデックスです。各画像は 512px 四方で、z17 では 1 ブロックが 1 論理ピクセルです。z22 までの拡大は z17 の画像を使います。404 は透明として扱います。別オリジンから直接画像を読む場合はタイル側で CORS を許可してください。

未ログイン時はワールド一覧から地図を開き、移動・ズーム・表示設定を利用できます。ログインするとワールドの作成や地図の編集ができ、ログアウトすると閲覧に戻ります。

初回ログイン時に表示名を設定できます。Skip を選ぶと現在の名前を使います。表示名は後からアカウントメニューの Edit display name で変更できます。

認証は既存の OIDC と HttpOnly Cookie を使います。API のログイン復帰先を GPUI 版と同じオリジンに設定してください。開発用ログインは API が有効にしている場合に表示されます。

## 編集の自動保存と復元

通常版でサインインして編集すると、最後の操作から約0.5秒後に下書きをこのブラウザの IndexedDB に保存します。連続操作中も約5秒ごとに保存します。画面下の「Saved locally」で保存を確認できます。サーバーに公開するには Review → Publish を使います。

同じアカウントでワールドを開くと、保存日時の新しい順に下書きが表示されます。

- **Restore** で地図の位置とズーム、選択、描きかけの図形、Undo / Redo、入力途中のタグや高さ、公開コメントを復元します。すべて Undo した場合も履歴が残ります。
- **Start new** で既存の下書きを残して新しく編集します。別タブでも独立して作業できます。「Editing in another tab」と表示されたら、編集中のタブを閉じて Refresh を押します。
- **Discard** で確認後に対象の下書きを削除します。公開成功時もその下書きだけを削除します。公開に失敗した場合やログアウト後も下書きは残ります。

一覧に戻る前とログアウト前に保存を待ち、失敗した場合は移動を中止します。「Autosave failed」が表示された場合はタブを閉じず、ブラウザの空き容量やサイトデータの保存設定を確認して再試行してください。タブを離れる際は保存中の内容を一時的に localStorage にも退避します。旧版の sessionStorage の下書きは初回読み込み時に移行します。

下書きは端末間で同期されません。サイトデータの削除やブラウザによるストレージの消去で失われます。共用端末ではログアウト後もローカルデータが残る点に注意してください。オフライン閲覧と standalone 版では復元できません。

## 操作

- ドラッグで移動、ホイールでズーム、Shift とスクロールで移動。縮小すると、次のタイルが届くまで読み込み済みの範囲を縮小表示します。
- 白い頂点や選択中の線・面の中点をドラッグすると、グリッドに吸着した位置につながっている線や面が追従します。地図上で離すと確定し、地図の外で離すと取り消します。ドラッグ全体を Undo 1 回で戻せます。
- 1 で点、2 で線、3 で面。金色の点がスナップ後の配置位置です。線や面では既存の頂点を共有できます。面は3点以上置いてから始点をクリックすると閉じます。Enter で確定、Esc でキャンセル。
- 選択中の線や面の中点で頂点を追加します。線を選び、別の線または内側の頂点を右クリックするとインスペクターで結合・分割できます。
- Delete または Backspace で削除、Cmd/Ctrl+Z で取り消し、Cmd/Ctrl+Shift+Z または Cmd/Ctrl+Y でやり直し。
- Review で変更と検証結果を確認し、Publish から公開します。競合時は変更を保持します。自動マージと Relation 編集は対象外です。

## ライブラリ

- `catlas-core` は描画に依存しないグラフ、履歴、検証と API データ変換です。フィーチャーは `packages/gpui/crates/catlas-core/features.json` をコンパイル時に読み込みます。
- `catlas-map` は独立した平面地図ライブラリです。計算と空間検索はホスト上でも利用でき、GPUI の Map ウィジェットと PNG 読み込みは wasm32 用です。ネイティブ用の描画バックエンドは含みません。
- `catlas-ui` はテーマ、アイコン、ヘッダーなど、画面間で共通の表示部品を提供します。
- `catlas-workspace` は地図、編集状態、サイドバーの選択などを `Workspace` にまとめ、画面共通の操作を `WorkspaceHost` で定義します。
- `catlas-app` はブラウザでの起動、画面の組み立て、API と認証を担当します。`src/panels.rs` で各画面のトレイトを `Catlas` に実装します。

各画面は専用の crate に状態と描画処理を持ちます。画面同士は直接依存せず、別の画面に関わる操作はアプリに依頼します。

| crate              | 担当                                 | アプリとの接点  |
| ------------------ | ------------------------------------ | --------------- |
| `catlas-home`      | ワールド一覧、検索、作成フォーム     | `HomeHost`      |
| `catlas-inspector` | フィーチャー選択、属性と高さの編集   | `InspectorHost` |
| `catlas-review`    | 差分の確認、検証結果、公開フォーム   | `ReviewHost`    |
| `catlas-history`   | 変更履歴、地図上の比較、履歴グラフ   | `HistoryHost`   |
| `catlas-settings`  | 表示設定、キャッシュ管理、ビルド情報 | `SettingsHost`  |

個別の画面は `cargo check -p catlas-inspector --target wasm32-unknown-unknown --locked` のように確認できます。履歴グラフのテストはホスト上で `cargo test -p catlas-history --locked` を実行します。

### 地図の使い方

```rust
use catlas_map::{LayerGroup, Map, Marker, Point, Projection, TileLayer};

let tiles = TileLayer::new("/tiles/world/{z}/{x}/{y}.png")
    .tile_size(512)
    .native_zoom_range(8..=17)
    .pixelated(true);
let map = Map::new(tiles, Projection::cartesian(17.0))
    .center(Point::new(0.0, 0.0))
    .zoom_range(8.0..=22.0);
let mut layers = LayerGroup::default();
layers.add(Marker::layer(1, Point::new(64.0, 32.0)).draggable(true));
```

GPUI の `Context<Map>` から `map.set_layers(layers, cx)` でまとめて反映します。個別操作には `add_layer` と `remove_layer`、独自レイヤーには `Layer::append` を使います。ID は利用側で一意にし、描画順の後ろにある図形を優先してヒットテストします。`MapEvent` の Drag と Drop は操作の通知で、座標をどう更新するかは利用側で決めます。

## 検証

```sh
vp run gpui:test
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p catlas-app -p catlas-map -p catlas-core --target wasm32-unknown-unknown --locked -- -D warnings
vp run gpui:build
vp exec playwright install chromium firefox webkit
vp run gpui:e2e
CATLAS_BROWSER=firefox vp run gpui:e2e
CATLAS_BROWSER=webkit vp run gpui:e2e
```

E2E はビルド済みのアプリを一時配信し、API と認証を模擬します。標準ではタイル欠損を再現し、`CATLAS_TEST_TILE` に PNG の絶対パスを指定すると原点タイルとして使います。インストール済みの Chrome で実行する場合は `CHROME_CHANNEL=chrome` を指定してください。

## Standalone での静的配信

API やデータベースを用意せず、CLI / Paper が生成したタイルを閲覧できます。ログイン、編集、API に保存した点・線・面の表示はありません。

初回はリポジトリのルートで設定例をコピーし、公開するワールドに合わせて編集します。作成済みの場合はそのまま編集してください。

```sh
cp -n packages/gpui/standalone.config.example.json packages/gpui/standalone.config.json
```

`standalone.config.json` は Git 管理対象外です。各ワールドに一意の slug（英小文字と数字をハイフンで区切った1〜64文字）、表示名 name、次のどちらかを指定します。

- `tileDir` は生成済みの `world.json` があるディレクトリです。設定ファイルからの相対パスまたは絶対パスを指定します。既存の設定と `{z}/{x}/{y}.gif` または `.png` の画像を `tiles/{slug}/` にコピーします。タイルは生成しません。
- `configUrl` は外部配信する `world.json` の HTTP(S) URL です。別オリジンの場合は設定と画像の両方で CORS を許可します。

```json
{
  "worlds": [
    { "slug": "survival", "name": "Survival World", "tileDir": "./target/tiles/survival" },
    {
      "slug": "creative",
      "name": "Creative World",
      "configUrl": "https://example.com/creative/world.json"
    }
  ]
}
```

```sh
vp run gpui:build:standalone
```

毎回 `packages/gpui/dist-standalone/` を空にして、ビューアー、公開用の `worlds.json`、指定したローカルタイルを出力します。原本は出力先の外に置いてください。設定ファイルがない場合は警告を表示し、空の一覧を出力します。更新前の画像が残る場合は地図の Reload を使ってください。

出力先の中身を HTTPS で配信します。Wasm は `application/wasm`、Service Worker は JavaScript として配信してください。サブディレクトリにも配置でき、URL の書き換え設定は不要です。例えば `/catlas/` が一覧、`/catlas/?world=survival#17/120/-45` が指定位置の地図です。

手元では `python3 -m http.server 8080 --bind 127.0.0.1 --directory packages/gpui/dist-standalone` を実行し、http://127.0.0.1:8080/ を開きます。ビルド後に `vp run gpui:e2e:standalone` でテスト用の一覧とタイルを使った動作確認ができます。

## サードパーティーライセンス

`gpui:build` と `gpui:build:standalone` は配信先に `licenses.html` と `license-sources/` を生成します。両方を配信してください。
`gpui:dev` と `gpui:debug` はライセンス収集を省略し、Licenses リンクを表示しません。

Nix を使わずに本番ビルドする場合は `cargo install cargo-about --version 0.9.0 --locked --features cli` を実行してください。
Cargo の依存取得後に cargo-about で原文を収集し、MPL の配布ソースは Cargo の標準レジストリキャッシュからコピーします。
不足する MIT 原文は crate のリポジトリと `.cargo_vcs_info.json` のコミットを使い、GitHub から取得します。
検証済みの原文は `target/license-cache/` に保存されます。キャッシュがない場合は raw.githubusercontent.com への接続が必要です。
取得や検証に失敗するとビルドが停止します。エラーに表示された crate の配布内容、上流のライセンスと接続状況を確認してください。
