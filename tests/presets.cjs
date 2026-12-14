const assert = require('node:assert/strict');
const test = require('node:test');
const presets = require('../web/presets.js');

function setup(fields) {
  const current = { encoder: {
    input: {net: {mode:'passthrough'}}, video: {}, audio: { tracks: [] },
    rtmp: {url:'rtmp://a.rtmp.youtube.com/live2', portrait_url:''},
    srt: {host:'rtmp://a.rtmp.youtube.com/live2'}, outputs:[{enabled:true}],
    rsp: {}, hls: {}, record: {}, captions: {youtube:{}},
  }};
  const result = presets.configure(current, {platform:'youtube', base:presets.destinations.youtube.server,
    key:'key-1', key2:'key-2', dual:false, quality:'1080p30', ...fields});
  assert.equal(current.encoder.input.net.mode,'passthrough');
  return result.encoder;
}

test('YouTube combines URL and key and disables invalid SRT destination', () => {
  const e = setup({base:'rtmp://a.rtmp.youtube.com/live2/',key:' key-1 ',dual:true});
  assert.equal(e.rtmp.url,'rtmp://a.rtmp.youtube.com/live2/key-1');
  assert.equal(e.rtmp.portrait_url,'rtmp://a.rtmp.youtube.com/live2/key-2');
  assert.equal(e.srt.host,'');
  assert.ok(e.rtmp.skip_srt);
  assert.equal(e.input.net.mode,'transcode');
  assert.equal(e.video.gop_ms,2000);
  assert.equal(e.audio.tracks[0].bitrate_kbps,128);
});
test('Reject empty, duplicate or wrong destination keys', () => {
  for(const options of [{key:' '},{key2:'key-1',dual:true},{base:'rtmp://invalid/live2'},{key:'•••'}])
    assert.throws(()=>setup(options));
});
test('Platform presets use separate addresses', () => {
  for (const platform of ['twitch','facebook','vimeo','custom']) {
    const base=presets.destinations[platform].server || 'rtmps://example.org/live';
    const e=setup({platform,base,dual:true});
    assert.equal(presets.detect(e.rtmp.url),platform);
    assert.deepEqual(presets.split(e.rtmp.url),[base,'key-1']);
    assert.equal(e.rtmp.portrait,false);
  }
});
test('Local rehearsal requires no key and disables other outputs', () => {
  const e=setup({platform:'local',key:''});
  assert.ok(e.rtmp.local_test && e.rtmp.skip_srt);
  assert.ok(!e.rsp.enabled && !e.hls.enabled && !e.outputs[0].enabled && !e.record.enabled);
});
test('4K presets use Lanczos and account for the second output', () => {
  for (const fps of [25,30,50,60]) for (const codec of ['h264','h265','av1']) {
    const quality = '2160p'+fps;
    const plan = presets.settings(quality,'youtube',codec,true);
    const e = setup({codec,quality,dual:true});
    assert.deepEqual([e.video.width,e.video.height,e.video.fps,e.video.scale_quality,e.video.codec],[3840,2160,fps,'high',codec]);
    assert.equal(e.video.bitrate_kbps,codec==='h264'?(fps>30?50000:42000):(fps>30?35000:30000));
    assert.equal(plan.vertical,codec==='h264'?(fps>30?17000:14000):(fps>30?12000:10000));
    assert.equal(e.rtmp.portrait,true);
  }
  assert.throws(()=>presets.settings('2160p30','twitch'));
});
test('Use the available upload with reserve, never below minimum', () => {
  const result = presets.settings('2160p50','youtube','h264',true,60);
  assert.ok(result.total<=45 && result.bitrate_kbps<50000 && !result.insufficient);
  assert.throws(()=>setup({quality:'2160p60',dual:true,upload:20}));
  assert.equal(setup({platform:'local',quality:'2160p60',upload:2}).video.bitrate_kbps,50000);
});
test('Reload masked keys, preserve both endpoints and reject redirects', () => {
  const e=setup({dual:true});
  for (const prop of ['url','portrait_url']) e.rtmp[prop]=presets.destinations.youtube.server+'/•••';
  const options={platform:'youtube',quality:'2160p25',base:presets.destinations.youtube.server,key:'•••',key2:'•••',dual:true};
  const next=presets.configure({encoder:e},options);
  assert.equal(next.encoder.rtmp.url,e.rtmp.url);
  assert.equal(next.encoder.rtmp.portrait_url,e.rtmp.portrait_url);
  assert.throws(()=>presets.configure({encoder:e},{...options,base:'rtmps://b.rtmps.youtube.com/live2'}));
});
test('Warn only after startup and sustained frame loss', () => {
  const below = (uptime_s,frames,fps) => presets.belowRealtime({uptime_s,frames,fps},50);
  assert.equal(below(5,100,20),false);
  assert.equal(below(12,594,39),false);
  assert.equal(below(12,400,34),true);
  assert.equal(below(15,520,50),false);
});

test('Fractional rate, latency and independent backup budget',()=>{
  for (const height of [1080,2160]) {
    const e=setup({quality:height+'p59.94',latency:'realtime',backup:true});
    assert.equal(e.video.ntsc,true);
    assert.equal(e.rtmp.latency,'realtime');
    assert.equal(e.rtmp.backup,true);
  }
  assert.throws(()=>setup({quality:'2160p60',backup:true,upload:30}));
  assert.equal(setup({platform:'local',backup:true}).rtmp.backup,false);
  assert.equal(presets.settings('1080p30','youtube','h264',false,0,true).total,28.256);
});
