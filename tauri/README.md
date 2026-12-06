# Idobata Presenter（井戸端会議 プレゼン用アプリ）

オンラインチャット「井戸端会議」の発表者向け macOS アプリです。Keynote、PowerPoint、Google スライドなどの画面下端に、参加者のキャラクターが歩いて話す帯を重ねます。[井戸端会議](https://idobata.pleasure-lab.workers.dev)

帯は透明な最前面ウィンドウです。クリックは下のアプリに届くので、そのままスライドを操作できます。画面のすみには参加用の QR コードも出せます。床の柄、帯の高さと表示先、QR コードの大きさと位置は設定で変えられます。

## ダウンロード

配布された Tauri 版の DMG は、Mac の機種に合わせて選びます。自分で作る場合は下のビルド手順を参照してください。[Idobata Presenter のリリース一覧](https://github.com/mikamin-in-the-wind/idobata-presenter/releases)

| Mac の種類 | DMG |
|---|---|
| Apple シリコン（M1 以降） | `Idobata Presenter_<版>_aarch64.dmg` |
| Intel | `Idobata Presenter_<版>_x64.dmg` |

機種はアップルメニューの「この Mac について」で確認できます。DMG を開き、`Idobata Presenter.app` を「アプリケーション」にドラッグしてください。

### はじめて開くとき

Developer ID 署名と公証を行っていないビルドです。開こうとした際に開発元を確認できない旨の警告が出たら、「システム設定」→「プライバシーとセキュリティ」のセキュリティ欄で「このまま開く」を選び、画面の指示に従ってください。[Apple の案内](https://support.apple.com/ja-jp/102445)

## 使いかた

1. 合言葉が空の状態で起動すると設定画面が開きます。チャット画面の「ステージ」に入るときと同じ合言葉を入力し、「保存して反映」を押します。
2. プレゼンを始めると、画面下端に帯が重なります。表示先が「自動」のときは外部ディスプレイを優先します。画面下端ぴったりに出す場合は「Dock・タスクバーを避けて置く」をオフにします。
3. 参加者に QR コードを見せます。スマホで読み取ると「ステージ」に入れます。

| 操作 | ショートカット |
|---|---|
| 設定を開く | Cmd+Shift+O |
| 帯を隠す・出す | Cmd+Alt+B |
| QR コードを出す・隠す | Cmd+Alt+Q |
| 終了 | Cmd+Shift+Q |

操作メニューはメニューバーの吹き出しアイコンから開けます。標準サーバーと開発用の `http://localhost:5173` では、帯の右下にマウスを近づけると出る ⚙ からも開けます。

## 自分で作る

Node.js、Rust、Xcode Command Line Tools が必要です。macOS 上で次のコマンドを実行します。

```bash
npm ci
npx tauri dev
npx tauri build
```

Apple シリコンで通常ビルドした成果物は `src-tauri/target/release/bundle/macos/` と `src-tauri/target/release/bundle/dmg/` に出ます。Apple シリコンから Intel 向けビルドを作る場合は、Rust の Intel 向けターゲットを追加してビルドします。

```bash
rustup target add x86_64-apple-darwin
npx tauri build --target x86_64-apple-darwin
```

Intel 向けの成果物は `src-tauri/target/x86_64-apple-darwin/release/bundle/` に出ます。

### Tauri の DMG 作成でエラーが出たとき

`.app` をビルドし、`scripts/make-dmg.sh` で DMG にします。スクリプトは `hdiutil` で DMG を作成し、そのチェックサムを検証します。

```bash
npx tauri build --bundles app
scripts/make-dmg.sh \
  "src-tauri/target/release/bundle/macos/Idobata Presenter.app" \
  "src-tauri/target/release/bundle/dmg/Idobata Presenter_0.2.0_aarch64.dmg"

npx tauri build --target x86_64-apple-darwin --bundles app
scripts/make-dmg.sh \
  "src-tauri/target/x86_64-apple-darwin/release/bundle/macos/Idobata Presenter.app" \
  "src-tauri/target/x86_64-apple-darwin/release/bundle/dmg/Idobata Presenter_0.2.0_x64.dmg"
```

## しくみ

サーバーの `overlay.html` を Tauri の透明な WebView に表示します。標準サーバーは `https://idobata.pleasure-lab.workers.dev` です。合言葉は URL の `#` 以降に入るため、ページを取得する HTTP リクエストには含まれません。設定は `~/Library/Application Support/com.pleasurelab.idobata.presenter/settings.json` に保存されます。
