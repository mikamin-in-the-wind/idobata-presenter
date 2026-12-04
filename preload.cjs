// 設定画面に、設定の読み書きだけを渡す（Node の機能そのものは渡さない）。
const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('overlaySettings', {
  get: () => ipcRenderer.invoke('settings:get'),
  save: (next) => ipcRenderer.invoke('settings:save', next),
});
