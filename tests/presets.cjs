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
