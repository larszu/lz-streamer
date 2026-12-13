"use strict";
const streaming = (() => {
  const destinations = {
    local: { name: 'Lokaler Test', server: '' },
    youtube: { name: 'YouTube', server: 'rtmps://a.rtmps.youtube.com/live2' },
    twitch: { name: 'Twitch', server: 'rtmp://live.twitch.tv/app', limit: 6000 },
    facebook: { name: 'Facebook', server: 'rtmps://live-api-s.facebook.com:443/rtmp', limit: 6000 },
    vimeo: { name: 'Vimeo', server: 'rtmps://rtmp-global.cloud.vimeo.com:443/live', limit: 6000 },
    custom: { name: 'RTMP', server: '', limit: 6000 },
  };
  const profiles = {
    '720p30': [1280, 720, 30, 8000],
    '1080p30': [1920, 1080, 30, 14000],
    '1080p50': [1920, 1080, 50, 17000],
    '1080p60': [1920, 1080, 60, 17000],
  };
  function detect(url) {
    if (/^rtmps?:\/\/[ab]\.rtmps?\.youtube\.com(?::\d+)?\/live2(?:\/|$)/i.test(url)) return 'youtube';
    return Object.keys(destinations).find(id => destinations[id].server && url.startsWith(destinations[id].server + '/')) || 'custom';
  }
  function split(value) {
    const clean = value.trim().replace(/\/+$/, '');
    if (!clean || clean.endsWith('/live2') || !/^rtmps?:\/\/[^/]+\/.+\//i.test(clean)) return [clean, ''];
    const i = clean.lastIndexOf('/');
    return [clean.slice(0, i), clean.slice(i + 1)];
  }
  function target(base, key, platform) {
    base = base.trim().replace(/\/+$/, '');
    key = key.trim();
    if (!/^rtmps?:\/\/[^\s/@?#]+\/[^\s?#]+$/i.test(base)) throw new Error('Bitte die vollständige Stream-URL mit rtmp:// oder rtmps:// eingeben.');
    if (platform !== 'custom' && detect(base + '/') !== platform) throw new Error('Diese Adresse gehört nicht zum gewählten Preset.');
    if (!key || /\s|:\/\//.test(key)) throw new Error('Bitte nur den Stream-Key ohne Adresse oder Leerzeichen einfügen.');
    if (platform === 'youtube' && (!base.endsWith('/live2') || !/^[a-zA-Z0-9_-]+$/.test(key) && key !== '•••'))
      throw new Error('Die YouTube-URL muss auf /live2 enden. Den Key separat eingeben.');
    return base + '/' + key;
  }
  function settings(quality, platform) {
    const [width, height, fps, rate] = profiles[quality];
    const limit = destinations[platform].limit;
    return {width, height, fps, bitrate_kbps:limit ? (height === 720 ? 4000 : limit) : rate};
  }
  function configure(current, { platform, base, key, key2, dual, follow, quality }) {
    const next = structuredClone(current);
    const e = next.encoder;
    const local = platform === 'local';
    dual = platform === 'youtube' && dual;
    const url = local ? e.rtmp.url : target(base, key, platform);
    const portrait = dual ? target(base, key2, platform) : '';
    if (dual && url === portrait && key.trim() !== '•••') throw new Error('Für Hochformat brauchst du einen zweiten Stream-Key.');
    for (const [value, old] of [[url, e.rtmp.url], [portrait, e.rtmp.portrait_url]]) {
      if (value.endsWith('/•••') && value !== old) throw new Error('Die Stream-URL hat sich geändert. Bitte den Key erneut eingeben.');
    }
    const {width, height, fps, bitrate_kbps} = settings(quality, platform);
    Object.assign(e.video, { width, height, fps, bitrate_kbps, codec: 'h264', encoder: 'auto',
      interlaced: false, chroma: '420-8', transfer: 'sdr', gop_ms: 2000, bframes: 0,
      profile: '', level: '', extra: '', entropy: 'auto' });
    Object.assign(e.rtmp, { enabled: true, skip_srt: true, local_test: local, url, portrait: dual,
      portrait_url: dual ? portrait : e.rtmp.portrait_url, follow_motion: follow, center_pct: 50 });
    if (/^rtmps?:/i.test(e.srt.host)) Object.assign(e.srt, { host: '', mode: 'listener' });
    e.input.net.mode = 'transcode';
    e.audio.enabled = true;
    if (e.audio.tracks.length) e.audio.tracks[0].bitrate_kbps = 128;
    else e.audio.tracks.push({bitrate_kbps:128});
    e.outputs.forEach(out => { out.enabled = false; });
    e.rsp.enabled = false;
    e.hls.enabled = false;
    if (local) {
      e.record.enabled = false;
      e.captions.youtube.enabled = false;
    }
    return next;
  }
  return { destinations, profiles, split, detect, configure, settings };
})();
if (typeof module !== 'undefined') module.exports = streaming;
