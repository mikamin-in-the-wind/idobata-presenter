const form = document.getElementById('f');
const fields = form.elements;
const errorMessage = document.getElementById('err');
const save = form.querySelector('button');
const { invoke } = window.__TAURI__.core;

document.getElementById('show').onchange = (event) => {
  fields.key.type = event.target.checked ? 'text' : 'password';
};

invoke('get_settings').then(({ settings, floors, displays }) => {
  fields.floor.replaceChildren(...floors.map(([id, label]) => new Option(label, id)));
  fields.display.replaceChildren(
    new Option('自動（外部ディスプレイがあればそちら）', 'auto'),
    ...displays.map(({ id, label }) => new Option(label, id)),
  );
  const monitor = displays.find(({ id }) => id === settings.display)
    ?? displays.find(({ name }) => name === settings.display);
  if (!monitor && settings.display !== 'auto') {
    fields.display.add(new Option(settings.display, settings.display));
  }
  for (const key of ['server', 'key', 'floor', 'height', 'qrSize', 'qrPos']) {
    fields[key].value = settings[key];
  }
  fields.display.value = monitor?.id ?? settings.display;
  fields.avoidBars.checked = settings.avoidBars !== false;
  save.disabled = false;
}).catch((error) => {
  errorMessage.textContent = String(error);
});

form.onsubmit = async (event) => {
  event.preventDefault();
  const key = fields.key.value.normalize('NFKC').trim();
  if (key && (key.length < 4 || key.length > 64)) {
    errorMessage.textContent = '合言葉は 4〜64 文字にしてください';
    return;
  }
  try {
    new URL(fields.server.value);
  } catch {
    errorMessage.textContent = 'サーバーの URL が正しくありません';
    return;
  }

  errorMessage.textContent = '';
  save.disabled = true;
  try {
    await invoke('save_settings', {
      next: {
        server: fields.server.value,
        key,
        floor: fields.floor.value,
        height: fields.height.value,
        display: fields.display.value,
        avoidBars: fields.avoidBars.checked,
        qrSize: fields.qrSize.value,
        qrPos: fields.qrPos.value,
      },
    });
  } catch (error) {
    errorMessage.textContent = String(error);
    save.disabled = false;
  }
};
