# Catlas GPUI Web Editor

GPUI と WebAssembly を使った地図エディタです。Rust API とルートの Cargo ワークスペースおよび Cargo.lock を共有します。以下のコマンドはリポジトリのルートで実行します。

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

### 地図の位置を共有する

ワールド編集画面の URL には `#ズーム/X/Z` の順で地図の中心位置が入ります。例えば `/worlds/world#17.5/120/-45` を開くと、ズーム 17.5 で X=120、Z=-45 を中心に表示します。移動やズームを終えると URL が更新され、ブラウザの戻るボタンで前のページに戻れます。各値は小数第2位まで記録されます。

### 表示設定

テーマとタイルグリッドの表示設定は、変更時にブラウザの `localStorage` に自動保存されます。同じオリジンの全ワールドと `/sample` で共通です。初期値はダークテーマ、グリッド非表示です。保存が制限されている場合も、開いている画面では設定を変更できます。

### タイルキャッシュ

Vite は `web/tile-worker.ts?worker&url` を通じてモジュール形式の Service Worker をビルドします。本番では `/tile-worker.js` を HTTPS で JavaScript として配信してください。開発時は localhost または 127.0.0.1 を使います。

公開タイルは Cookie なしで取得し、ワールドと URL テンプレート別に Cache Storage に保存します。画像と 404 は配信元の `Cache-Control: max-age`、次いで `Expires` に従い、期限後の次回取得時に再検証します。明示的な期限がなければ画像は手動更新、404 は15分です。`no-cache` は再利用時に検証し、`no-store` と `private` は永続保存しません。`must-revalidate` または `no-cache` がある場合、検証が必要な画像は通信失敗時にも再利用しません。ブラウザによるストレージ削除や容量制限を受けます。設定ファイルと API は対象外です。

地図の Reload は表示範囲を再確認します。ETag がある画像は `If-None-Match` を送信し、304 なら保存済み画像を使います。外部配信では CORS で `ETag`、`Age`、`Date` を公開し、`If-None-Match` を許可してください。配信側 CDN のキャッシュは残ります。

左バー下の歯車（Settings）の Cache ページで画像と 404 の件数を確認し、現在の地図または全地図のタイルを削除できます。削除後の表示は移動・ズームまたは Reload まで維持されます。

### ローカルのタイル

開発サーバーは既定で `packages/gpui/target/tiles/world` を配信します。隣の catlas にある survivalworld から生成する例です。初回は、全リージョンを含むディレクトリから生成してください。

```sh
cargo run --release --manifest-path ../catlas/Cargo.toml -p catlas -- render \
  ../catlas/assets/survivalworld/region --min-zoom 8 --out packages/gpui/target/tiles/world
vp run gpui:dev
```

既存の出力を使う場合は `CATLAS_TILE_DIR` を指定します。部分的な出力ではズーム階層が揃っていても地図に穴が残ります。例えば X が -512 から -1、Z が 0 から 511 の範囲には `17/-1/0.png` が必要です。縮小時の `16/-1/0.png` では右上の区画に対応します。

- `/sample` は地図だけのサンプルです。API なしでマーカーのドラッグ、線、面、タイルの表示を試せます。
- `/` でワールドを選択・作成します。別ターミナルで PostGIS を用意し、既存の設定で `cargo run -p catlas-api` を起動してください。
- `/worlds/world` は slug が world の編集画面です。API が停止中でも地図上でローカル編集できます。
- Rust を変更したら開発サーバーを再起動して Wasm を再生成します。生成した JS と Wasm は必ず同じビルドの組で配信します。

### ワールドの作成

サインイン後、一覧の「Create world」で名前とスラッグを入力します。スラッグを空欄にすると、名前を小文字に変換して空白をハイフンに置き換えます。日本語の名前には英小文字と数字、区切りのハイフンでスラッグを指定してください。

「Config URL」には `/tiles/my-world/world.json` のようなパスか HTTP(S) URL を指定します。既存 world には自動設定されません。移行前に旧 URL を控え、移行後に作成者が `PATCH /api/worlds/{worldSlug}` で `{"configUrl":"/tiles/my-world/world.json"}` を登録してください。未設定なら背景なしで編集できます。

CLI と Paper が出力する設定の例です。

```json
{ "version": 1, "tiles": { "path": "{z}/{x}/{y}.gif", "size": 512, "minZoom": 8, "maxZoom": 17 } }
```

画像パスは設定ファイルの URL を基準に解決します。配信元が異なる場合は JSON と画像の両方で CORS を許可してください。取得失敗時はマップの更新ボタンで再試行できます。

## 配信と設定

`vp run gpui:build` が出力する `packages/gpui/dist` を HTTPS で配信し、Wasm の MIME タイプを `application/wasm` にします。アプリの各ルートは index.html にフォールバックし、`/api` と `/tiles` は各サービスに転送します。ブラウザは WebGPU を優先し WebGL2 にフォールバックします。URL 末尾の `?webgl` で WebGL2 を指定できます。GPUI の WebPlatform をシングルスレッドで初期化し、ブラウザの日本語フォントを併用します。

| 環境変数             | 既定値と用途                                                                        |
| -------------------- | ----------------------------------------------------------------------------------- |
| CATLAS_API_ORIGIN    | 開発用の API 転送先。既定は http://127.0.0.1:3000                                   |
| CATLAS_TILE_ORIGIN   | 開発用のタイル転送先。/tiles 以下のパスをそのまま転送                               |
| CATLAS_TILE_DIR      | 開発用のローカル PNG ディレクトリ。直下に 17、16 などのズームディレクトリがあるもの |
| CATLAS_TILE_WORLD    | ローカル PNG に割り当てる slug。既定は world                                        |
| CATLAS_TILE_TEMPLATE | サンプル用のテンプレート。既定は `/tiles/{worldSlug}/{z}/{x}/{y}.png`               |
| CATLAS_MIN_ZOOM      | サンプル用の最小ズーム。0〜17、既定は 8。z16 と z17 のみの出力なら 16 を指定        |

ワールドの X が右、Z が下です。タイル URL の z はズーム、y はワールド Z 方向の符号付きインデックスです。各画像は 512px 四方で、z17 では 1 ブロックが 1 論理ピクセルです。z22 までの拡大は z17 の画像を使います。404 は透明として扱います。別オリジンから直接画像を読む場合はタイル側で CORS を許可してください。

未ログイン時はワールド一覧から地図を開き、移動・ズーム・表示設定を利用できます。ログインするとワールドの作成や地図の編集ができ、ログアウトすると閲覧に戻ります。

認証は既存の OIDC と HttpOnly Cookie を使います。API のログイン復帰先を GPUI 版と同じオリジンに設定してください。開発用ログインは API が有効にしている場合に表示されます。ログアウト時とワールド一覧に戻る前に、未公開の編集を同じタブの sessionStorage へユーザー・ワールド別に退避します。同じアカウントでワールドを開くと復元します。容量不足時は移動を中止します。タブを閉じた後の永続保存や自動バックアップはありません。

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
- `catlas-app` はブラウザ画面、API と認証を担当します。[サンプル](crates/catlas-app/src/sample.rs) は catlas-map と GPUI だけで図形を配置し、ドラッグに応答します。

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
cargo clippy -p catlas-app -p catlas-map -p catlas-core --all-targets --locked -- -D warnings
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
