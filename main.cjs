// プレゼン画面の下端に、井戸端会議の overlay ページを重ねる薄いアプリ。
// 透明・枠なし・最前面・クリック素通り。描画や同期はすべて Web 側（overlay.html）がやる。
//
// 設定（サーバーの URL・合言葉・床・帯の高さ・ディスプレイ）は設定画面で変える。
//   開く: 帯の右下にマウスを近づけると出る歯車、メニューバー / タスクトレイのアイコン、
//         または Cmd+Shift+O（Windows は Ctrl+Shift+O）
//   帯を隠す・出す: 同じメニュー、または Cmd+Alt+B（Windows は Ctrl+Alt+B）
//   QRコードを出す・隠す: 同じメニュー、または Cmd+Alt+Q（Windows は Ctrl+Alt+Q）
//   終了: 同じメニューの「終了」、または Cmd+Shift+Q（Windows は Ctrl+Shift+Q）
// 開発用の環境変数:
//   OVERLAY_URL       設定を無視してこの URL を出す（例: デモ）
//   OVERLAY_SNAPSHOT  読み込み 3 秒後のウィンドウ内容を、この PNG に保存する（動作確認用）
const fs = require('node:fs');
const path = require('node:path');
const { app, BrowserWindow, Menu, Tray, globalShortcut, ipcMain, nativeImage, screen } = require('electron');
const QRCode = require('qrcode');

const FLOORS = [
  ['wood', '木'],
  ['tatami', 'たたみ'],
  ['grass', 'しばふ'],
  ['stone', '石'],
  ['none', 'なし（透明）'],
];
const QR_SIZES = {
  small: { label: '小', width: 132, height: 132, imageWidth: 120 },
  medium: { label: '中', width: 200, height: 250, imageWidth: 160 },
  large: { label: '大', width: 260, height: 320, imageWidth: 220 },
};
const QR_POSITIONS = [
  ['tr', '右上'],
  ['tl', '左上'],
  ['br', '右下'],
  ['bl', '左下'],
];
// avoidBars: Dock・タスクバー・メニューバーを避けて置く（帯がそれらを隠さない）
const DEFAULTS = {
  server: 'https://idobata.pleasure-lab.workers.dev',
  key: '',
  floor: 'wood',
  height: 260,
  display: 'auto',
  avoidBars: true,
  qrSize: 'medium',
  qrPos: 'tr',
  qrVisible: false,
};
const TOGGLE_KEY = 'CommandOrControl+Alt+B';
const TOGGLE_QR_KEY = 'CommandOrControl+Alt+Q';
const QR_MARGIN = 24;

let win = null;
let qrWin = null;
let qrUpdate = 0;
let settingsWin = null;
let tray = null;
let settings = { ...DEFAULTS };

// ---------- 設定の保存 ----------
const settingsPath = () => path.join(app.getPath('userData'), 'settings.json');
function qrSettings(next) {
  return {
    qrSize: Object.keys(QR_SIZES).includes(next.qrSize) ? next.qrSize : DEFAULTS.qrSize,
    qrPos: QR_POSITIONS.some(([id]) => id === next.qrPos) ? next.qrPos : DEFAULTS.qrPos,
    qrVisible: next.qrVisible === true,
  };
}
function loadSettings() {
  try {
    settings = { ...DEFAULTS, ...JSON.parse(fs.readFileSync(settingsPath(), 'utf8')) };
    Object.assign(settings, qrSettings(settings));
  } catch {
    settings = { ...DEFAULTS };
  }
}
function saveSettings(next) {
  const height = Math.round(Number(next.height));
  settings = {
    server: String(next.server || DEFAULTS.server)
      .trim()
      .replace(/\/+$/, ''),
    key: String(next.key ?? '').trim(),
    floor: FLOORS.some(([id]) => id === next.floor) ? next.floor : DEFAULTS.floor,
    height: Number.isFinite(height) ? Math.min(600, Math.max(120, height)) : DEFAULTS.height,
    display: String(next.display ?? 'auto'),
    avoidBars: next.avoidBars !== false,
    ...qrSettings(next),
  };
  fs.mkdirSync(path.dirname(settingsPath()), { recursive: true });
  fs.writeFileSync(settingsPath(), JSON.stringify(settings, null, 2));
}

/** 合言葉は # の後ろに付ける（サーバーへの HTTP リクエストには乗らない）。 */
function overlayUrl() {
  if (process.env.OVERLAY_URL) return process.env.OVERLAY_URL;
  const q = new URLSearchParams({ room: 'stage', floor: settings.floor });
  const hash = settings.key ? `#${new URLSearchParams({ key: settings.key })}` : '';
  return `${settings.server}/overlay.html?${q}${hash}`;
}

// ---------- 重ねるウィンドウ ----------
function pickDisplay() {
  const all = screen.getAllDisplays();
  const chosen = all.find((d) => String(d.id) === settings.display);
  if (chosen) return chosen;
  const primary = screen.getPrimaryDisplay();
  return all.find((d) => d.id !== primary.id) ?? primary; // 自動: プロジェクター（外部ディスプレイ）を優先
}

function place() {
  if (!win && !qrWin) return;
  const d = pickDisplay();
  // workArea は Dock・タスクバー・メニューバーを除いた範囲
  const { x, y, width, height } = settings.avoidBars ? d.workArea : d.bounds;
  const stripTop = y + height - settings.height;
  win?.setBounds({ x, y: stripTop, width, height: settings.height });
  if (qrWin) {
    const area = d.workArea;
    const size = QR_SIZES[settings.qrSize];
    const top = area.y + QR_MARGIN;
    // 下に置くときは、作業領域に収めながら帯の上端を避ける。
    const bottom = Math.min(area.y + area.height, stripTop);
    qrWin.setBounds({
      x: settings.qrPos.endsWith('l') ? area.x + QR_MARGIN : area.x + area.width - size.width - QR_MARGIN,
      y: settings.qrPos.startsWith('b') ? Math.max(top, bottom - size.height - QR_MARGIN) : top,
      width: size.width,
      height: size.height,
    });
  }
}

function createOverlay() {
  win = new BrowserWindow({
    transparent: true,
    backgroundColor: '#00000000',
    frame: false,
    hasShadow: false,
    resizable: false,
    movable: false,
    focusable: false, // キー入力をスライド側から奪わない
    skipTaskbar: true,
    alwaysOnTop: true,
    webPreferences: { backgroundThrottling: false, preload: path.join(__dirname, 'overlay-preload.cjs') },
  });
  // クリックは下のアプリへ素通り。forward でマウスの位置だけはページに届け、歯車ボタンを出し入れする
  win.setIgnoreMouseEvents(true, { forward: true });
  win.setAlwaysOnTop(true, 'screen-saver');
  win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true }); // 全画面アプリの上にも出す
  place();
  win.loadURL(overlayUrl());

  if (process.env.OVERLAY_SNAPSHOT) {
    win.webContents.once('did-finish-load', () =>
      setTimeout(async () => {
        const img = await win.webContents.capturePage();
        fs.writeFileSync(process.env.OVERLAY_SNAPSHOT, img.toPNG());
        console.log('snapshot saved', img.getSize());
        console.log('bounds', win.getBounds());
        console.log(
          'gear',
          await win.webContents.executeJavaScript("typeof window.overlayApp + ' ' + !!document.querySelector('button')"),
        );
      }, 3000),
    );
  }

  // Windows では PowerPoint のスライドショーも最前面に来るので、定期的に前へ戻す
  if (process.platform === 'win32') setInterval(() => win && !win.isDestroyed() && win.moveTop(), 2000);
}

async function updateQr(window) {
  const update = ++qrUpdate;
  const isCurrent = () => qrWin === window && update === qrUpdate;
  const { server, key, qrSize } = settings;
  const query = { size: qrSize };
  if (key) {
    try {
      const url = `${server}/#key=${encodeURIComponent(key)}`;
      query.image = await QRCode.toDataURL(url, {
        margin: 1,
        width: QR_SIZES[qrSize].imageWidth,
        errorCorrectionLevel: 'M',
      });
    } catch {
      query.error = '1';
    }
  }

  // 設定の保存や表示の切り替えが続いたら、古い QR は出さない。
  if (!isCurrent()) return;
  try {
    await window.loadFile(path.join(__dirname, 'qr.html'), { query });
    if (isCurrent() && !window.isVisible()) window.showInactive();
  } catch {
    if (isCurrent()) {
      console.error('QRコードの画面を読み込めませんでした。');
      window.destroy();
    }
  }
}

function createQr() {
  const { width, height } = QR_SIZES[settings.qrSize];
  qrWin = new BrowserWindow({
    width,
    height,
    show: false,
    transparent: true,
    backgroundColor: '#00000000',
    frame: false,
    hasShadow: false,
    resizable: false,
    movable: false,
    focusable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    webPreferences: { nodeIntegration: false },
  });
  qrWin.on('closed', () => {
    qrWin = null;
    buildTrayMenu();
  });
  qrWin.setAlwaysOnTop(true, 'screen-saver');
  qrWin.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true });
  place();
  updateQr(qrWin);
  buildTrayMenu();
}

function toggleQr() {
  saveSettings({ ...settings, qrVisible: !qrWin });
  if (qrWin) qrWin.destroy();
  else createQr();
}

function applySettings() {
  place();
  win?.loadURL(overlayUrl());
  if (qrWin) updateQr(qrWin);
  buildTrayMenu();
}

/** 帯をもう一度出す。macOS では隠すと「最前面・全画面の上・全スペース」の指定が外れることがあるので、出すたびにかけ直す。 */
function showStrip() {
  if (!win) return;
  win.setAlwaysOnTop(true, 'screen-saver');
  win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true });
  win.setIgnoreMouseEvents(true, { forward: true });
  place();
  win.showInactive(); // スライド側からフォーカスを奪わない
  win.moveTop();
}

function toggleVisible() {
  if (!win) return;
  if (win.isVisible()) win.hide();
  else showStrip();
  buildTrayMenu();
}

// 帯のページ（overlay-preload.cjs）から: 歯車の上にいる間だけクリックを受け取る / メニューを開く
ipcMain.on('overlay:interactive', (_e, on) => win?.setIgnoreMouseEvents(!on, { forward: true }));
ipcMain.on('overlay:menu', () => {
  Menu.buildFromTemplate(menuTemplate()).popup({ window: win });
  win?.setIgnoreMouseEvents(true, { forward: true }); // メニューを開いたら素通りに戻す
});

// ---------- 設定画面 ----------
function openSettings() {
  if (settingsWin) return settingsWin.focus();
  settingsWin = new BrowserWindow({
    width: 460,
    height: 692,
    title: '井戸端会議 overlay の設定',
    resizable: false,
    webPreferences: { preload: path.join(__dirname, 'preload.cjs') },
  });
  settingsWin.setMenu(null);
  settingsWin.loadFile(path.join(__dirname, 'settings.html'));
  settingsWin.on('closed', () => (settingsWin = null));
}

ipcMain.handle('settings:get', () => ({
  settings,
  floors: FLOORS,
  displays: screen.getAllDisplays().map((d, i) => ({
    id: String(d.id),
    label: `${i + 1}: ${d.label || 'ディスプレイ'} (${d.bounds.width}×${d.bounds.height})`,
  })),
}));
ipcMain.handle('settings:save', (_e, next) => {
  saveSettings({ ...next, qrVisible: settings.qrVisible });
  applySettings();
  settingsWin?.close();
});

// ---------- メニューバー / タスクトレイ ----------
/** 16×16 の吹き出しアイコン（画像ファイルを持たずに作る。Windows ではアイコンが無いとトレイに出ない）。 */
function trayIcon() {
  const size = 16;
  const buf = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y++)
    for (let x = 0; x < size; x++) {
      const body = x >= 1 && x <= 14 && y >= 2 && y <= 10;
      const tail = y >= 11 && y <= 13 && x >= 4 && x <= 4 + (13 - y);
      if (!body && !tail) continue;
      const i = (y * size + x) * 4;
      buf[i + 3] = 255; // BGRA の A（色は黒）
    }
  const img = nativeImage.createFromBitmap(buf, { width: size, height: size });
  if (process.platform === 'darwin') img.setTemplateImage(true); // メニューバーの明暗に合わせる
  return img;
}

function menuTemplate() {
  return [
    { label: settings.key ? `合言葉: 設定済み` : '合言葉: 未設定', enabled: false },
    {
      label: win?.isVisible() === false ? '帯を表示する' : '帯を隠す',
      accelerator: TOGGLE_KEY,
      click: toggleVisible,
    },
    {
      label: qrWin ? 'QRコードを隠す' : 'QRコードを表示',
      accelerator: TOGGLE_QR_KEY,
      click: toggleQr,
    },
    {
      label: 'QRの大きさ',
      submenu: Object.entries(QR_SIZES).map(([id, { label }]) => ({
        label,
        type: 'radio',
        checked: settings.qrSize === id,
        click: () => {
          saveSettings({ ...settings, qrSize: id });
          place();
          if (qrWin) updateQr(qrWin);
          buildTrayMenu();
        },
      })),
    },
    {
      label: 'QRの位置',
      submenu: QR_POSITIONS.map(([id, label]) => ({
        label,
        type: 'radio',
        checked: settings.qrPos === id,
        click: () => {
          saveSettings({ ...settings, qrPos: id });
          place();
          buildTrayMenu();
        },
      })),
    },
    {
      label: 'Dock・タスクバーを避ける',
      type: 'checkbox',
      checked: settings.avoidBars,
      click: () => {
        saveSettings({ ...settings, avoidBars: !settings.avoidBars });
        place();
        buildTrayMenu();
      },
    },
    { label: '設定…', accelerator: 'CommandOrControl+Shift+O', click: openSettings },
    {
      label: '床',
      submenu: FLOORS.map(([id, label]) => ({
        label,
        type: 'radio',
        checked: settings.floor === id,
        click: () => {
          saveSettings({ ...settings, floor: id });
          applySettings();
        },
      })),
    },
    { label: '再読み込み', click: () => win?.reload() },
    { type: 'separator' },
    { label: '終了', accelerator: 'CommandOrControl+Shift+Q', click: () => app.quit() },
  ];
}

function buildTrayMenu() {
  tray?.setContextMenu(Menu.buildFromTemplate(menuTemplate()));
}

app.whenReady().then(() => {
  if (process.platform === 'darwin') app.dock?.hide(); // Dock に出ない常駐アプリにすると全画面の Space にも乗りやすい
  loadSettings();
  createOverlay();
  if (settings.qrVisible) createQr();
  screen.on('display-added', place);
  screen.on('display-removed', place);
  screen.on('display-metrics-changed', place);

  globalShortcut.register('CommandOrControl+Shift+Q', () => app.quit());
  globalShortcut.register('CommandOrControl+Shift+O', openSettings);
  globalShortcut.register(TOGGLE_KEY, toggleVisible);
  globalShortcut.register(TOGGLE_QR_KEY, toggleQr);

  tray = new Tray(trayIcon());
  tray.setToolTip('井戸端会議 overlay');
  buildTrayMenu();

  if (!settings.key && !process.env.OVERLAY_URL) openSettings(); // はじめては設定から
});

// 設定画面を閉じてもアプリは終わらない（重ねるウィンドウは残す）
app.on('window-all-closed', () => {});
app.on('will-quit', () => globalShortcut.unregisterAll());
