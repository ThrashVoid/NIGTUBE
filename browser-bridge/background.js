importScripts('page.js', 'endpoint-cache.js');
const endpoints = new MusicEndpointCache();
let port = null, tabId = null, profile = '', polling = false, managed = false, wantedId = '', lastError = '', profileAt = 0, revision = 0, profileRefreshing = false;
const validMusic = tab => { try { return new URL(tab.url).origin === 'https://music.youtube.com'; } catch { return false; } };
async function chooseTab() {
  if (tabId !== null) { try { const tab = await chrome.tabs.get(tabId); if (validMusic(tab)) return tabId; } catch {} }
  const tabs = await chrome.tabs.query({ url: 'https://music.youtube.com/*' });
  const tab = tabs.find(t => t.active) || tabs[0];
  if (!tab) throw new Error('Open YouTube Music in this browser and sign in.');
  tabId = tab.id; profile = ''; profileAt = 0; return tabId;
}
async function execute(action, value) {
  const id = await chooseTab();
  const results = await chrome.scripting.executeScript({ target: { tabId: id }, world: 'MAIN', func: musicPageCommand, args: [action, value ?? null] });
  if (results[0]?.error) throw new Error(results[0].error.message || 'Music request failed.');
  if (results[0]?.result === undefined) throw new Error('Music tab is loading or the request failed. Open the tab and try again.');
  if (results[0]?.result?.__bridgeError) throw new Error(results[0].result.__bridgeError);
  return results[0].result;
}
function findProfile(v) {
  if (!v || typeof v !== 'object') return '';
  const h = v.activeAccountHeaderRenderer;
  if (h) { const text = x => x?.simpleText || x?.runs?.map(r => r.text || '').join('') || ''; return text(h.accountName) || text(h.email); }
  for (const child of Object.values(v)) { const name = findProfile(child); if (name) return name; }
  return '';
}
function send(value) { try { port?.postMessage(value); } catch {} }
function connect() {
  if (port) return;
  try {
    port = chrome.runtime.connectNative('com.nigtube.bridge');
    port.onMessage.addListener(message => handle(message));
    port.onDisconnect.addListener(() => { lastError = chrome.runtime.lastError?.message || 'SkewPlay disconnected'; port = null; if (managed) { execute('pause').catch(() => {}); managed = false; } setTimeout(connect, 4000); });
    lastError = ''; poll();
  } catch (e) { port = null; lastError = e.message; }
}
async function handle(message) {
  try {
    if (message.kind === 'request') {
      const value = message.route === 'player/status' ? await execute('status') : await execute('request', { route: message.route, body: message.body });
      if (message.route !== 'player/status') endpoints.remember(value);
      send({ kind: 'result', request: message.request, value }); return;
    }
    if (message.kind !== 'command') return;
    if (!['playTrack', 'play', 'pause', 'toggle', 'seek', 'volume', 'stop'].includes(message.action)) throw new Error('Unsupported control');
    if (message.action === 'playTrack') { wantedId = message.value.id; managed = true; revision++; }
    const value = message.action === 'playTrack' ? { ...message.value, endpoint: endpoints.get(message.value.id) } : message.value;
    await execute(message.action, value);
    if (message.action === 'stop') { managed = false; wantedId = ''; }
  } catch (e) {
    lastError = e.message;
    if (message.kind === 'request') send({ kind: 'result', request: message.request, error: e.message });
    else send({ kind: 'error', id: wantedId, error: e.message });
  }
}
async function poll() {
  if (polling || !port) return;
  polling = true;
  try {
    const value = await execute('status');
    send({ kind: 'status', ...value, profile, revision });
    if (!profileRefreshing && Date.now() - profileAt > 15000) {
      profileAt = Date.now(); profileRefreshing = true;
      execute('request', { route: 'account/account_menu', body: {} })
        .then(data => { profile = findProfile(data); lastError = ''; })
        .catch(e => { profile = ''; lastError = e.message; })
        .finally(() => { profileRefreshing = false; });
    }
  } catch (e) { lastError = e.message; send({ kind: 'status', id: '', state: -1, profile: '', error: e.message }); }
  finally { polling = false; }
}
setInterval(poll, 350);
chrome.alarms.create('bridge', { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(() => { connect(); poll(); });
chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
chrome.tabs.onRemoved.addListener(id => { if (id === tabId) { tabId = null; profile = ''; } });
chrome.runtime.onMessage.addListener((message, sender, reply) => {
  if (sender.id !== chrome.runtime.id) return;
  if (message.action === 'connect') {
    (async () => { const tabs = await chrome.tabs.query({ url: 'https://music.youtube.com/*' }); const tab = tabs.find(t => t.active) || tabs[0] || await chrome.tabs.create({ url: 'https://music.youtube.com/' }); tabId = tab.id; profileAt = 0; profile = ''; connect(); await chrome.tabs.update(tab.id, { active: true }); reply({ connected: !!port, profile, error: lastError }); })().catch(e => reply({ error: e.message })); return true;
  }
  if (message.action === 'status') reply({ connected: !!port, profile, error: lastError });
});
connect();
