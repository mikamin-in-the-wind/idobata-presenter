// 帯のページ（overlay.html）に、歯車ボタン用の 2 つの操作だけを渡す。
// ページはサーバーから読み込むので、Node の機能や設定の中身は渡さない。
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('overlayApp', {
  /** true の間だけ、帯がクリックを受け取る（歯車の上にいるとき）。 */
  setInteractive: (on) => ipcRenderer.send('overlay:interactive', on === true),
  /** 帯のメニュー（隠す・設定・床・終了など）を開く。 */
  openMenu: () => ipcRenderer.send('overlay:menu'),
});
