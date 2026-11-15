const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { webcrypto } = require('node:crypto');
(async () => {
 let fetched = 0, navigated = '', gain = 0.6;
 const p = { getVideoData: () => ({ video_id:'abcdefghijk', title:'Track', author:'Artist' }), getPlayerState: () => 1,
  setVolume:n => {gain=n/100;}, unMute:()=>{}, mute:()=>{}, playVideo:()=>{}, pauseVideo:()=>{}, seekTo:()=>{} };
 const context = { URL, TextEncoder, Uint8Array, AbortSignal, structuredClone, crypto:webcrypto, location:{href:'https://music.youtube.com/watch?v=abcdefghijk',pathname:'/watch'},
  CustomEvent: class {constructor(type, options){this.type=type;this.detail=options.detail;}},
  document:{cookie:'SAPISID=test-only-not-real',querySelector:s => s==='#movie_player'?p:s==='video'?{currentTime:12,duration:60,volume:gain,paused:false}:s==='ytmusic-app'?{dispatchEvent:e=>{navigated=e.detail.endpoint.watchEndpoint.videoId;}}:null},
  window:{ytcfg:{get:k=>({INNERTUBE_CONTEXT:{client:{clientVersion:'test'}},SESSION_INDEX:1})[k]}},
  fetch:async (url,options)=>{fetched++;assert.equal(url.origin,'https://music.youtube.com');assert.equal(options.credentials,'include');assert.match(options.headers.Authorization,/^SAPISIDHASH /);return {ok:true,json:async()=>({contents:[]})};} };
 vm.createContext(context);vm.runInContext(fs.readFileSync(__dirname+'/page.js','utf8'),context);
 const run=context.musicPageCommand;
 assert.equal((await run('status')).id,'abcdefghijk');
 assert.equal((await run('playTrack',{id:'bad'})).__bridgeError,'Invalid song');
 assert.equal(navigated,'');await run('playTrack',{id:'12345678901'});assert.equal(navigated,'12345678901');
 const endpoint={videoId:'zyxwvutsrqp',playlistId:'RDAMVMzyxwvutsrqp',params:'music-context'};
 await run('playTrack',{id:'zyxwvutsrqp',endpoint});assert.equal(navigated,'zyxwvutsrqp');
 const Cache=require('./endpoint-cache.js');const cache=new Cache();cache.remember({navigationEndpoint:{watchEndpoint:endpoint}});assert.deepEqual(cache.get('zyxwvutsrqp'),endpoint);
 endpoint.params='changed';assert.equal(cache.get('zyxwvutsrqp').params,'music-context');
 cache.remember({watchEndpoint:{videoId:'bad'}});assert.equal(cache.get('bad'),undefined);
 await run('volume',100);assert.equal(gain,1);await run('volume',0);assert.equal(gain,0);
 assert.ok((await run('volume',500)).__bridgeError);
 assert.ok((await run('request',{route:'https://evil.example',body:{}})).__bridgeError);assert.equal(fetched,0);
 const response=await run('request',{route:'browse',body:{browseId:'FEmusic_home'}});assert.ok(response.contents);assert.equal(fetched,1);
 assert.equal(JSON.stringify(response).includes('test-only-not-real'),false);
 context.document.cookie='';assert.ok((await run('request',{route:'browse',body:{}})).__bridgeError);
 console.log('Browser controls, request allowlist, volume and credential isolation passed.');
})().catch(e=>{console.error(e);process.exitCode=1;});
