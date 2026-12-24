import { app, BrowserWindow, Menu } from 'electron';

Menu.setApplicationMenu(process.platform === 'darwin' ? Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }, { role: 'windowMenu' }]) : null);

function open() {
  const window = new BrowserWindow({ width: 800, height: 600, useContentSize: true, show: false, webPreferences: { spellcheck: false } });
  window.once('ready-to-show', () => window.show());
  window.loadFile('index.html');
}

app.whenReady().then(() => {
  open();
  app.on('activate', () => {
    if (!BrowserWindow.getAllWindows().length) open();
  });
});
app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
