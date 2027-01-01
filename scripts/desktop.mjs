// Offline playback tests with a synthetic media element. No account or audio hardware needed.
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

// Links for crash recovery arrive on their own schedule, so keep them apart.
const handlers = {}, reports = [], links = [], nodes = [], filters = [];
const video = {currentTime:42, duration:300, volume:.5, paused:false,
  pause() { this.paused=true; }, async setSinkId(id) {this.sinkId=id;}};
let sources=0, contexts=[], limiters=[], disconnects=0, gains=[], analysers=[], rafCallbacks=[];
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
  createDynamicsCompressor(){const c=audioNode();limiters.push(c);return c;}
  createAnalyser(){const a=audioNode();analysers.push(a);return a;}
  createMediaElementSource(v){assert.equal(v,video);sources++;return audioNode();}
  async setSinkId(id){this.sinkId=id;}
}
const addEventListener = (name,fn)=>handlers[name]=fn;
const send = (name,detail)=>handlers["m24-"+name]({detail});
const win={ipc:{postMessage:s=>{const r=JSON.parse(s);(r.event==="resume"?links:reports).push(r);}},innerWidth:800};
let bar=null, moviePlayer=null;
const rootAttrs = new Map();
const document={
  hidden:false,
  hasFocus:()=>true,
  createElement:tag=>({tag,style:{},remove(){const i=nodes.indexOf(this);if(i>=0)nodes.splice(i,1);},textContent:"",
    attrs:{},setAttribute(k,v){this.attrs[k]=v;},removeAttribute(k){delete this.attrs[k];},
    children:[],append(...items){this.children.push(...items);},replaceChildren(...items){this.children=items;},scrollTo(){},
    addEventListener(name,fn){this["on"+name]=fn;},
    getContext:()=>({clearRect(){},fillRect(){},beginPath(){},moveTo(){},lineTo(){},stroke(){}})}),
  head:{append(){}},body:{append(n){nodes.push(n);}},
  documentElement:{
    toggleAttribute(k,v){v?rootAttrs.set(k,""):rootAttrs.delete(k);},
    setAttribute(k,v){rootAttrs.set(k,String(v));},
    removeAttribute(k){rootAttrs.delete(k);},
    hasAttribute(k){return rootAttrs.has(k);}
  },
  querySelector:q=>q==="#movie_player" ? moviePlayer : q.includes("video")? video : q.startsWith("ytmusic-player-bar") ? bar : null,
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
assert.equal(links[0].value,"https://music.youtube.com/watch?v=abcdefghijk&list=PLdemo&t=42s");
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
const songBar=bar;
bar.isConnected=false;
bar={isConnected:true,querySelector:q=>q.includes(".title")?{textContent:"A video"}:
  q===".byline, .subtitle"?{textContent:"Player artist • 1.8B views • 19M likes"}:null};
handlers.timeupdate({target:actual});
assert.equal(reports.at(-1).value.title,"A video");
assert.equal(reports.at(-1).value.album,undefined,"a view count is not an album");
bar.isConnected=false;
bar=songBar;
bar.isConnected=true;
handlers.timeupdate({target:actual});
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

// The equalizer alone must pass through the limiter: raised bands would distort otherwise.
const last=limiters.at(-1);
send("options",{equalizer:true});
assert.equal(filters.at(-1).next,last,"equalizer feeds the limiter");
// Loudness matching: a quiet song is raised, a loud one is lowered only as far as YouTube has not.
const loudness=audioConfig=>{
  moviePlayer={getVideoData:()=>({video_id:"abcdefghijk"}),getPlayerResponse:()=>({playerConfig:{audioConfig}})};
  send("options",{normalize:true});
  return Math.round(20*Math.log10(gains[3].gain.value)*100)/100;
};
assert.equal(loudness({loudnessDb:-13,trackAbsoluteLoudnessLkfs:-20,loudnessTargetLkfs:-7}),6);
assert.equal(loudness({loudnessDb:3,trackAbsoluteLoudnessLkfs:-4,loudnessTargetLkfs:-7}),-7);
assert.equal(loudness({loudnessDb:-4}),4);
assert.equal(loudness({loudnessDb:-40}),12,"the change is limited to 12 dB");
assert.equal(loudness({}),0);
send("options",{normalize:true,normalizeMode:"live"});
assert.equal(gains[0].next,last,"the live compressor is still available");

// Skips each part once, and again when the song repeats.
send("options",{skips:true});
video.duration=200;
const at=time=>{video.currentTime=time;handlers.timeupdate({target:video});return video.currentTime;};
send("skips",{video:"abcdefghijk",segments:[[0,12],[150,200]]});
assert.equal(at(1),12);
assert.equal(at(2),2,"going back into a part plays it");
assert.equal(at(151),200);
at(199);
assert.equal(at(.5),12,"a repeated song is skipped again");
send("skips",{video:"otherothero",segments:[[0,12]]});
assert.equal(at(1),1,"parts of another video are ignored");

// A cancelled sleep fade restores the volume, and a second fade does not keep a lowered one.
video.volume=.8;
send("fade",30);
video.volume=.2;
send("fade",30);
assert.equal(video.volume,.8);
video.volume=.3;
send("fade",-1);
assert.equal(video.volume,.8);
assert.equal(video.paused,false);

// Lyrics panel: timed lines can be clicked, plain ones are only listed.
send("options",{lyrics:true,lyricsPanel:true});
const panel=nodes.find(n=>n.id==="m24-lyrics-panel"), line=nodes.find(n=>n.id==="m24-lyrics");
send("lrc",{text:"[00:10.00]One\n[00:20.00]Two",auto:false});
at(21);
assert.deepEqual(panel.list.children.map(row=>row.attrs["aria-current"]),[undefined,"true"]);
assert.equal(line.hidden,true,"the panel replaces the floating line");
panel.list.children[0].onclick();
assert.equal(video.currentTime,10);
send("app","lyrics");
assert.ok(panel.hidden);
assert.equal(line.hidden,false);
send("lrc","");
send("lrc",{text:"Word\nAnother",auto:true,plain:true});
assert.deepEqual(panel.list.children.map(row=>row.tag+row.textContent),["pWord","pAnother"]);
send("options",{});
assert.ok(!nodes.includes(panel));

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
console.log("PASS: optional audio, EQ limits and bypass, loudness, skipping, lyrics panel, output, playback state, resume, lyrics, timer, Discord artwork and Universal theme validation.");

