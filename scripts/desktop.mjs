// Offline playback tests with a synthetic media element. No account or audio hardware needed.
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const handlers = {}, reports = [], nodes = [], filters = [];
const video = {currentTime:42, duration:300, volume:.5, paused:false,
  pause() { this.paused=true; }, async setSinkId(id) {this.sinkId=id;}};
let sources=0, contexts=[], disconnects=0, gains=[], analysers=[], rafCallbacks=[];
function audioNode(){
  return {connect(target){this.next=target; return target;},disconnect(){disconnects++;this.next=null;},
    gain:{value:1},frequency:{value:0},threshold:{value:0},ratio:{value:1},knee:{value:0},attack:{value:0},release:{value:0},
    fftSize:256,smoothingTimeConstant:0.8,frequencyBinCount:128,getByteFrequencyData(arr){arr.fill(120);}};
}
class AudioContext {
  destination={};
  state="running";
  constructor(){contexts.push(this);}
  async suspend(){this.state="suspended";}
  async resume(){this.state="running";}
  createBiquadFilter(){ const f=audioNode();filters.push(f);return f; }
  createGain(){const g=audioNode();gains.push(g);return g;}
  createDynamicsCompressor(){return audioNode();}
  createAnalyser(){const a=audioNode();analysers.push(a);return a;}
  createMediaElementSource(v){assert.equal(v,video);sources++;return audioNode();}
  async setSinkId(id){this.sinkId=id;}
}
const addEventListener = (name,fn)=>handlers[name]=fn;
const send = (name,detail)=>handlers["m24-"+name]({detail});
const win={ipc:{postMessage:s=>reports.push(JSON.parse(s))},innerWidth:800};
let bar=null;
const rootAttrs = new Map();
const document={
  hidden:false,
  hasFocus:()=>true,
  createElement:tag=>({tag,style:{},remove(){const i=nodes.indexOf(this);if(i>=0)nodes.splice(i,1);},textContent:"",setAttribute(){},
    getContext:()=>({clearRect(){},fillRect(){},beginPath(){},moveTo(){},lineTo(){},stroke(){}})}),
  head:{append(){}},body:{append(n){nodes.push(n);}},
  documentElement:{
    toggleAttribute(k,v){v?rootAttrs.set(k,""):rootAttrs.delete(k);},
    setAttribute(k,v){rootAttrs.set(k,String(v));},
    removeAttribute(k){rootAttrs.delete(k);},
    hasAttribute(k){return rootAttrs.has(k);}
  },
  querySelector:q=>q.includes("video")? video : q.startsWith("ytmusic-player-bar") ? bar : null,
  querySelectorAll:()=>[video],addEventListener
};
const navigator={mediaSession:{metadata:{title:"Test A",artist:"Sample",album:"Demo Album"}}};
let now=1800000000000;
let rafId=0;
const context=vm.createContext({Date:{now:()=>now},window:win,top:win,navigator,document,addEventListener,
  location:new URL("https://music.youtube.com/watch?v=abcdefghijk&list=PLdemo"),
  URL,URLSearchParams,AudioContext,clearInterval,setInterval,performance,Uint8Array,
  requestAnimationFrame:fn=>{rafCallbacks.push(fn);return ++rafId;},
  cancelAnimationFrame:()=>{rafCallbacks.length=0;},
  getComputedStyle:()=>({getPropertyValue:()=>"#ff4545"})});
const read=name=>fs.readFileSync(new URL("../"+name,import.meta.url),"utf8");
new vm.Script(read("app/src/settings.js"));
new vm.Script(read("app/src/page.js"));
vm.runInContext(read("app/src/playback.js"),context);
send("options",{});
assert.equal(sources,0);
assert.deepEqual(reports,[{event:"playing",value:true}]);
send("app","up"); assert.equal(video.volume,.55);
send("app","down"); assert.equal(video.volume,.5);
send("options",{resume:true,lyrics:true,notify:true,sink:"test"});
assert.equal(video.sinkId,"test");
assert.equal(reports.find(r=>r.event==="track").value.title,"Test A");
assert.equal(reports.find(r=>r.event==="resume").value,"https://music.youtube.com/watch?v=abcdefghijk&list=PLdemo&t=42s");
send("lrc","[00:00.00]First\n[00:42.00]Second");
assert.equal(nodes[0].textContent,"Second");
navigator.mediaSession.metadata.title="Test B";
handlers.timeupdate({target:video});
assert.equal(nodes[0].hidden,true);
video.paused=true;
navigator.mediaSession.metadata.title="Test C";
handlers.loadedmetadata({target:video});
assert.equal(reports.filter(r=>r.event==="track").length,2);
handlers.pause({target:video});
send("options",{equalizer:true,bands:[35,-18],normalize:true,notify:true});
assert.equal(sources,0);
video.paused=false;
handlers.play({target:video});
assert.equal(reports.filter(r=>r.event==="track").length,3);
const changed=disconnects;
send("options",{equalizer:true,bands:[35,-18],normalize:true,compact:true});
assert.equal(disconnects,changed);
video.paused=true;
handlers.pause({target:video});
assert.equal(contexts[0].state,"suspended");
video.paused=false;
handlers.play({target:video});
assert.equal(contexts[0].state,"running");
assert.equal(sources,1);assert.equal(filters.length,10);
assert.equal(filters[0].gain.value,12);assert.equal(filters[1].gain.value,-12);
send("options",{});
assert.equal(filters[0].next,null);
send("options",{equalizer:true});
assert.equal(sources,1);
send("fade",0);
assert.equal(video.paused,true);
// No Media Session metadata, a paused preview before the real player, and
// playback already underway when the first event arrives.
navigator.mediaSession=undefined;
bar={isConnected:true,querySelector:q=>q.includes(".title")?{textContent:"Player title"}:
  q===".byline, .subtitle"?{textContent:"Player artist • Album • 2026"}:null};
send("options",{notify:true,discord:true});
const actual={paused:false,ended:false};
handlers.timeupdate({target:actual});
assert.deepEqual(reports.at(-2),{event:"playing",value:true});
assert.equal(reports.at(-1).event,"track");
assert.equal(reports.at(-1).value.title,"Player title");
assert.equal(reports.at(-1).value.artist,"Player artist");
assert.equal(reports.at(-1).value.album,"Album");
assert.equal(reports.at(-1).value.videoId,"abcdefghijk");
const count=reports.length;
handlers.timeupdate({target:actual});
handlers.pause({target:video});
assert.equal(reports.length,count);
// Cover art often arrives after the song title. An update should be sent once.
const fromBar=bar.querySelector;
bar.querySelector=q=>q.includes("img.image") ? {src:"https://lh3.googleusercontent.com/art=w60-h60-l90-rj?x=1"} : fromBar(q);
handlers.timeupdate({target:actual});
assert.equal(reports.at(-1).value.artwork,"https://lh3.googleusercontent.com/art=w544-h544-l90-rj");
handlers.timeupdate({target:actual});
assert.equal(reports.length,count+1);
navigator.mediaSession={metadata:{title:"Player title",artist:"Player artist",artwork:[
  {src:"https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg?query=removed"},
  {src:"https://example.invalid/ignore.jpg"}
]}};
handlers.timeupdate({target:actual});
assert.equal(reports.at(-1).value.artwork,"https://i.ytimg.com/vi/abcdefghijk/hqdefault.jpg");
send("options",{notify:true,discord:true,discordArtwork:false});
assert.equal(reports.at(-1).value.artwork,undefined);
send("options",{notify:true,discord:true,discordArtwork:true});
assert.ok(reports.at(-1).value.artwork);
Object.assign(actual,{duration:240,currentTime:45,playbackRate:1});
handlers.durationchange({target:actual});
assert.deepEqual(reports.at(-1).value.timestamps,{start:1799999955,end:1800000195});
const progressCount=reports.length;
now+=5000; actual.currentTime+=5;
handlers.timeupdate({target:actual});
assert.equal(reports.length,progressCount);
actual.currentTime=120;
handlers.seeked({target:actual});
assert.deepEqual(reports.at(-1).value.timestamps,{start:1799999885,end:1800000125});
actual.playbackRate=2;
handlers.ratechange({target:actual});
assert.deepEqual(reports.at(-1).value.timestamps,{start:1799999945,end:1800000065});
actual.paused=true; handlers.pause({target:actual});
now+=10000; actual.paused=false; handlers.playing({target:actual});
assert.deepEqual(reports.at(-1).value.timestamps,{start:1799999955,end:1800000075});
send("options",{discord:true,discordProgress:false});
assert.equal(reports.at(-1).value.timestamps,undefined);
send("options",{discord:true});
assert.ok(reports.at(-1).value.timestamps);
actual.duration=Infinity; handlers.durationchange({target:actual});
assert.equal(reports.at(-1).value.timestamps,undefined);
send("options",{notify:true,discord:false});
assert.equal(reports.at(-1).value.artwork,undefined);
actual.paused=true; handlers.pause({target:actual});
assert.deepEqual(reports.at(-1),{event:"playing",value:false});

// Volume booster + limiter, crossfade, visualizer + eco mode, auto lyrics vs manual LRC,
// explicit play/pause, and progress reporting for taskbar/widget.
video.paused=false;
let playedCalls=0;
video.play=()=>{playedCalls++;video.paused=false;};
send("app","pause"); assert.equal(video.paused,true);
send("app","play"); assert.equal(video.paused,false); assert.equal(playedCalls,1);
send("options",{boost:true,boostGain:180,crossfade:true,crossfadeSec:4,visualizer:true,visualizerStyle:"bars",taskbarProgress:true,widget:true});
assert.equal(gains[1].gain.value,1.8);
assert.equal(analysers.length,1);
assert.ok(rafCallbacks.length>0,"visualizer schedules animation while playing and visible");
assert.ok(reports.some(r=>r.event==="progress"),"progress reported when taskbar/widget enabled");
// Crossfade ramps down near end of track.
video.currentTime=298; video.duration=300;
handlers.timeupdate({target:video});
assert.ok(gains[2].gain.value<0.8 && gains[2].gain.value>0.04,"crossfade attenuates end of track");
// Eco mode pauses HUD and stops visualizer loop immediately.
send("eco",{active:true,reason:"gaming"});
assert.equal(rootAttrs.get("data-m24-eco"),"gaming");
assert.equal(rootAttrs.has("data-m24-paused"),true);
assert.equal(rafCallbacks.length,0,"eco mode cancels visualizer frame loop");
send("eco",{active:false,reason:""});
assert.equal(rootAttrs.has("data-m24-eco"),false);
assert.ok(rafCallbacks.length>0,"visualizer resumes after eco mode ends");
// Disabling visualizer removes canvas and stops loop.
send("options",{lyrics:true});
assert.equal(rafCallbacks.length,0,"disabling visualizer stops loop");
// Manual LRC overrides auto LRC for the same track.
video.currentTime=10;
send("lrc",{text:"[00:05.00]Manual line",auto:false});
const lyricNode=nodes.find(n=>n.id==="m24-lyrics");
assert.equal(lyricNode.textContent,"Manual line");
send("lrc",{text:"[00:05.00]Auto line",auto:true});
assert.equal(lyricNode.textContent,"Manual line","manual LRC takes precedence over auto LRC");

const shared=vm.createContext({});
vm.runInContext(read("extension/settings.js"),shared);
const config=shared.M24.normalize({customAccent:"#1a2b3c",customFont:"url(x)",particleCount:10000,
  beamCount:-9,headingWeight:"bogus",textColor:"red; color: pink",fontPreset:"serif"});
assert.equal(config.customAccent,"#1a2b3c");
assert.equal(config.customFont,"");
assert.equal(config.textColor,"");
assert.equal(config.beamCount,0);
assert.equal(config.particleCount,80);
assert.equal(config.headingWeight,"site");
assert.equal(config.fontPreset,"serif");
const imported=shared.M24.importPreset({app:"Universal // system24",settings:{
  style:"hud",motion:false,saveResources:true,borderRadius:7,appOptions:{ytmusic:{glowSize:39,spacing:0}},
  siteRules:{"music.youtube.com":{custom:true,accent:"#112233",headingColor:"green"}}
}});
assert.equal(imported.customAccent,"#112233");
assert.equal(imported.headingColor,"#50c878");
assert.equal(imported.hudMotion,false);
assert.equal(imported.saver,true);
assert.equal(imported.glowStrength,39);
assert.equal(imported.spacing,0);
assert.equal(imported.radius,7);
assert.equal(imported.siteRules,undefined);
assert.deepEqual(shared.M24.importPreset(imported),imported);
assert.throws(()=>shared.M24.importPreset({unrelated:"data"}));
console.log("PASS: optional audio, EQ limits and bypass, output, playback state, resume, lyrics, timer, Discord artwork and Universal theme validation.");

