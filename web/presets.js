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
    '720p60': [1280,720,60,8000],
    '1440p30': [2560,1440,30,21000],
    '1440p60': [2560,1440,60,34000],
    '2160p59.94': [3840,2160,60,50000],
    '1080p59.94': [1920,1080,60,17000],
    '720p30': [1280, 720, 30, 8000],
    '2160p25': [3840, 2160, 25, 42000],
    '2160p30': [3840, 2160, 30, 42000],
    '2160p50': [3840, 2160, 50, 50000],
    '2160p60': [3840, 2160, 60, 50000],
    '1080p25': [1920, 1080, 25, 14000],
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
  // Primary and portrait targets share one upload budget. Reserve 25% for
  // variation and overhead, then allocate AAC before reducing video rates.
  function settings(quality, platform, codec = 'h264', dual = false, upload = 0, backup = false) {
    const [width, height, fps, rate] = profiles[quality];
    const enhanced = codec !== 'h264';
    const uhd = height === 2160, fast = fps > 30;
    const limit = destinations[platform].limit;
    if (limit && (uhd || enhanced)) throw new Error('4K und Enhanced RTMP bitte mit YouTube oder im lokalen Test verwenden.');
    const hd = enhanced ? (fast ? 12000 : 10000) : (fast ? 17000 : 14000);
    const small = enhanced ? 6000 : 8000;
    const recommended = limit ? (height === 720 ? 4000 : limit) :
      enhanced ? (uhd ? (fast ? 35000 : 30000) : height === 1440 ? (fast ? 24000 : 15000) : height === 720 ? small : hd) : rate;
    const floor = limit ? recommended : uhd ? (enhanced ? (fast ? 10000 : 8000) : (fast ? 14000 : 11000)) :
      height === 1440 ? (enhanced ? 6000 : fast ? 8000 : 7000) : height === 720 ? (enhanced ? 2000 : 3000) : (enhanced ? 4000 : fast ? 6000 : 5000);
    const portrait = dual ? (uhd ? hd : small) : 0;
    const copies=backup ? 2 : 1;
    const audio = 128*(copies+Number(dual));
    const budget = upload > 0 && platform !== 'local' ? Math.floor(upload * 750) - audio : Infinity;
    const minTotal = copies*floor + Math.min(floor, portrait);
    const insufficient = budget < minTotal;
    // The second encoder uses min(main rate, portrait preset).
    const available = Math.max(minTotal, budget);
    const bitrate_kbps = Math.min(recommended, Math.max(Math.floor(available / (copies+1)), Math.floor((available - portrait)/copies)));
    const vertical = Math.min(bitrate_kbps, portrait);
    return {width, height, fps, bitrate_kbps, vertical, recommended, insufficient,
      need: Math.ceil((copies*bitrate_kbps + vertical + audio) / 750),
      total: (copies*bitrate_kbps + vertical + audio) / 1000};
  }
  function configure(current, { platform, base, key, key2, dual, follow, quality, backup = false, latency = 'balanced', codec = 'h264', upload = 0 }) {
    const next = structuredClone(current);
    const e = next.encoder;
    const local = platform === 'local';
    backup = platform==='youtube' && backup;
    dual = platform === 'youtube' && dual;
    const url = local ? e.rtmp.url : target(base, key, platform);
    const portrait = dual ? target(base, key2, platform) : '';
    if (dual && url === portrait && key.trim() !== '•••') throw new Error('Für Hochformat brauchst du einen zweiten Stream-Key.');
    for (const [value, old] of [[url, e.rtmp.url], [portrait, e.rtmp.portrait_url]]) {
      if (value.endsWith('/•••') && value !== old) throw new Error('Die Stream-URL hat sich geändert. Bitte den Key erneut eingeben.');
    }
    const {width, height, fps, bitrate_kbps, insufficient} = settings(quality, platform, codec, dual, upload, backup);
    if (insufficient) throw new Error('Upload zu knapp. Kleinere Auflösung wählen oder Hochformat abschalten.');
    if (codec === 'av1') {
      e.record.enabled = false;
      e.captions.source = 'off';
      if (e.anc) Object.assign(e.anc, {st2038: false, scte35: false});
    }
    Object.assign(e.video, { width, height, fps, ntsc: quality.endsWith('59.94'), bitrate_kbps, codec, scale_quality: 'high', encoder: 'auto',
      interlaced: false, chroma: '420-8', transfer: 'sdr', gop_ms: 2000, bframes: 0,
      profile: '', level: '', extra: '', entropy: 'auto' });
    Object.assign(e.rtmp, { enabled: true, backup, latency, skip_srt: true, local_test: local, url, portrait: dual,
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
  function belowRealtime(status, fps) {
    return !!status && status.uptime_s >= 8 && fps > 0 &&
      status.fps < fps * 0.9 && status.frames < (status.uptime_s - 1) * fps * 0.9;
  }
  return { destinations, profiles, split, detect, target, configure, settings, belowRealtime };
})();
if (typeof module !== 'undefined') module.exports = streaming;
