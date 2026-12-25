# Catlas

Catlas は Rust 製の地理空間 API と、ブラウザで動く GPUI マップエディタで構成されています。

## エディタを試す

リポジトリのルートで次のコマンドを実行します。

```sh
nix develop
vp install
vp run gpui:dev
```

開発サーバーの URL に `/sample` を付けて開くと、API を起動せずに地図を試せます。
Rust の変更を反映するには開発サーバーを再起動してください。

デバッグビルドは `vp run gpui:debug`、本番ビルドは `vp run gpui:build` です。
ビルド環境、タイル配信、E2E の詳細は [GPUI エディタ](packages/gpui/README.md) を参照してください。

## API を起動する

Docker を起動し、初回は `.env.example` をもとに `.env` を作成します。
別のターミナルでリポジトリのルートから実行してください。

```sh
nix develop
vp run db:up
vp run db:migrate
cargo run -p catlas-api
```

[API のセットアップ](packages/api_rs/README.md) と [地理空間 API 仕様](docs/geospatial-api-spec.md) に認証やデータベースの詳細があります。

## 検証

```sh
vp check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --all-targets --locked
```

エディタだけをテストするには `vp run gpui:test` を実行します。
