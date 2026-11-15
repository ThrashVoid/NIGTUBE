class MusicEndpointCache {
  constructor() { this.items = new Map(); }
  remember(root) {
    const stack = [root]; let visited = 0;
    while (stack.length && visited++ < 60000) {
      const v = stack.pop(); if (!v || typeof v !== 'object') continue;
      const e = v.watchEndpoint;
      if (e && typeof e.videoId === 'string' && /^[A-Za-z0-9_-]{11}$/.test(e.videoId) && JSON.stringify(e).length < 12000) {
        this.items.delete(e.videoId); this.items.set(e.videoId, structuredClone(e));
        if (this.items.size > 600) this.items.delete(this.items.keys().next().value);
      }
      stack.push(...Object.values(v).filter(child => child && typeof child === 'object'));
    }
  }
  get(id) { return this.items.get(id); }
}
if (typeof module !== 'undefined') module.exports = MusicEndpointCache;
