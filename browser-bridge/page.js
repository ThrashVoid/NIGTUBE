// Runs only on music.youtube.com. Authentication remains inside the user's browser.
async function musicPageCommand(action, value) {
 try {
  const validId = id => typeof id === 'string' && /^[A-Za-z0-9_-]{11}$/.test(id);
  const player = () => document.querySelector('#movie_player');
  const video = () => document.querySelector('video');
  const metadata = () => {
    const p = player(), v = video(), data = p?.getVideoData?.() || {};
    const bar = document.querySelector('ytmusic-player-bar');
    const title = data.title || bar?.querySelector('.title')?.textContent?.trim() || '';
    const artist = data.author || bar?.querySelector('.byline')?.textContent?.trim() || '';
    const id = data.video_id || new URL(location.href).searchParams.get('v') || '';
    const state = p?.getPlayerState?.() ?? (v ? v.ended ? 0 : v.paused ? 2 : v.readyState < 3 ? 3 : 1 : -1);
    return { id: validId(id) ? id : '', title, artist, image: validId(id) ? `https://i.ytimg.com/vi/${id}/hqdefault.jpg` : '', state,
      position: Number(v?.currentTime || 0), duration: Number.isFinite(v?.duration) ? v.duration : 0,
      volume: v ? (v.muted ? 0 : v.volume * 100) : null, directLoad: typeof p?.loadVideoById === 'function', page: location.pathname };
  };
  if (action === 'status') return metadata();
  if (action === 'playTrack') {
    if (!validId(value?.id)) throw new Error('Invalid song');
    const p = player();
    if (p?.getVideoData?.()?.video_id === value.id) { p.playVideo(); return { accepted: true }; }
    const app = document.querySelector('ytmusic-app');
    if (!app) throw new Error('Wait for Music to finish loading.');
    app.dispatchEvent(new CustomEvent('yt-navigate', { bubbles: true, composed: true,
      detail: { endpoint: { watchEndpoint: value.endpoint?.videoId === value.id ? value.endpoint : { videoId: value.id } } } }));
    return { accepted: true };
  }
  if (['play', 'pause', 'toggle', 'seek', 'volume', 'stop'].includes(action)) {
    const p = player(), v = video();
    if (!p && !v) throw new Error('Choose a song in your Music tab first.');
    if (action === 'play') { if (p?.playVideo) p.playVideo(); else await v.play(); }
    if (action === 'pause' || action === 'stop') { if (p?.pauseVideo) p.pauseVideo(); else v.pause(); }
    if (action === 'toggle') { if (v?.paused || p?.getPlayerState?.() !== 1) { if (p?.playVideo) p.playVideo(); else await v.play(); } else { if (p?.pauseVideo) p.pauseVideo(); else v.pause(); } }
    if (action === 'seek') { if (!Number.isFinite(value) || value < 0) throw new Error('Invalid position'); if (p?.seekTo) p.seekTo(value, true); else v.currentTime = value; }
    if (action === 'volume') { if (!Number.isFinite(value) || value < 0 || value > 100) throw new Error('Invalid volume'); if (p?.setVolume) { p.setVolume(value); if (value > 0) p.unMute?.(); else p.mute?.(); } else { v.volume = value / 100; v.muted = value === 0; } }
    return { accepted: true };
  }
  if (action !== 'request') throw new Error('Unsupported Music command');
  const { route, body } = value || {};
  if (!['browse', 'search', 'music/get_search_suggestions', 'account/account_menu'].includes(route)) throw new Error('Unsupported Music request');
  const config = window.ytcfg;
  const get = key => config?.get?.(key);
  const context = structuredClone(get('INNERTUBE_CONTEXT') || {});
  if (!context.client?.clientVersion) throw new Error('Wait for Music to finish loading.');
  const cookies = document.cookie.split(';').map(s => s.trim().split(/=(.*)/s));
  const sid = cookies.find(([k]) => k === 'SAPISID')?.[1] || cookies.find(([k]) => k === '__Secure-3PAPISID')?.[1];
  if (!sid) throw new Error('Sign in to YouTube Music in this browser, then reconnect SkewPlay.');
  const now = Math.floor(Date.now() / 1000);
  const digest = await crypto.subtle.digest('SHA-1', new TextEncoder().encode(`${now} ${sid} https://music.youtube.com`));
  const hash = Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, '0')).join('');
  const headers = { 'Content-Type': 'application/json', 'Authorization': `SAPISIDHASH ${now}_${hash}`,
    'X-Goog-AuthUser': String(get('SESSION_INDEX') ?? '0'), 'X-Origin': 'https://music.youtube.com' };
  const page = get('DELEGATED_SESSION_ID');
  if (page) { headers['X-Goog-PageId'] = page; context.user = { ...context.user, onBehalfOfUser: page }; }
  const visitor = get('VISITOR_DATA') || context.client.visitorData;
  if (visitor) headers['X-Goog-Visitor-Id'] = visitor;
  const url = new URL(`https://music.youtube.com/youtubei/v1/${route}`);
  const key = get('INNERTUBE_API_KEY'); if (key) url.searchParams.set('key', key);
  const response = await fetch(url, { method: 'POST', credentials: 'include', headers,
    body: JSON.stringify({ ...body, context }), signal: AbortSignal.timeout(15000) });
  if (!response.ok) throw new Error(`Music request failed (${response.status}). Check your signed-in Music tab.`);
  const result = await response.json();
  if (result?.responseContext?.mainAppWebResponseContext?.loggedOut === true) throw new Error('Your Music tab is signed out. Sign in there first.');
  return result;
 } catch (error) { return { __bridgeError: String(error.message || error) }; }
}
