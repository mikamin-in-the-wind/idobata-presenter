# Idobata Presenter（井戸端会議 プレゼン用アプリ）

オンラインチャット「[井戸端会議](https://idobata.pleasure-lab.workers.dev)」の、発表者向けアプリです。
プレゼン画面（Keynote・PowerPoint・Google スライドなど、どのアプリでも）の下端に、参加者のキャラクターが歩いて話す帯を重ねます。

- 帯は透明・最前面で、クリックは下のアプリに素通りします。スライド操作のじゃまをしません。
- 参加用の QR コードを画面のすみに出せます。会場の人はスマホで読み取るだけで「ステージ」に入れます。
- 床の柄、帯の高さ、出すディスプレイ、QR コードの大きさと位置を設定で変えられます。

## ダウンロード

[Releases](https://github.com/mikamin-in-the-wind/idobata-presenter/releases/latest) から入手してください。

- Mac（Apple シリコン。M1 以降）: `idobata-presenter-<版>-mac-arm64.dmg`
- Mac（Intel）: `idobata-presenter-<版>-mac-x64.dmg`

  どちらか分からないときは、アップルメニュー →「この Mac について」の「チップ」を見てください。「Apple M…」なら arm64、「Intel」なら x64 です。
- Windows: `idobata-presenter-<版>-win-x64.exe`

### はじめて開くとき（署名していないアプリです）

- **Mac**: アプリを「アプリケーション」に入れ、右クリック →「開く」を選ぶと開けます。それでも開けないときは「システム設定」→「プライバシーとセキュリティ」の下にある「このまま開く」を押してください。
- **Windows**: 「Windows によって PC が保護されました」と出たら、「詳細情報」→「実行」を押してください。

## 使いかた

1. 起動すると設定画面が開きます。**合言葉** を入れて保存します（チャット画面の「ステージ」に入るときと同じ合言葉です）。
2. プレゼンを始めると、画面の下端に帯が重なります。
3. 参加者には QR コードを見せます。`Cmd+Alt+Q`（Windows は `Ctrl+Alt+Q`）で出し入れできます。

| 操作 | Mac | Windows |
|---|---|---|
| 設定を開く | Cmd+Shift+O | Ctrl+Shift+O |
| 帯を隠す・出す | Cmd+Alt+B | Ctrl+Alt+B |
| QR コードを出す・隠す | Cmd+Alt+Q | Ctrl+Alt+Q |
| 終了 | Cmd+Shift+Q | Ctrl+Shift+Q |

帯の右下にマウスを近づけると ⚙ が出て、同じメニューを開けます（メニューバー／タスクトレイのアイコンからも開けます）。

## 自分で作る

```bash
npm ci
npm start          # そのまま起動
npm run dist:mac   # Mac 用の .dmg（dist/ に出ます）
npm run dist:win   # Windows 用の .exe
```

`v` から始まるタグ（例: `v0.1.0`）を push すると、GitHub Actions が Mac と Windows のアプリを作り、Releases に置きます。

## しくみ

アプリは、サーバー（`https://idobata.pleasure-lab.workers.dev`）の `overlay.html` を透明なウィンドウに表示するだけです。合言葉は URL の `#` より後ろに入れるので、サーバーへのリクエストには乗りません。
