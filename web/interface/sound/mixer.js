// One listener per page. Only the optional private catalogue can name clips.
const levels = { Master: 75, Replies: 90, World: 45, Interface: 60, Alerts: 90 };
const priority = { World: 0, Interface: 1, Replies: 2, Alerts: 3 };
const voices = new Set(), cache = new Map(), pending = new Map();
const buses = {}, last = new Map(), variant = new Map();
let clips, context, epoch = 0, latestReply = 0, bytes = 0;

export function installSounds(sounds) {
  if (!sounds || !window.AudioContext) return;
  clips = new Map(Object.entries(sounds).filter(([, ids]) =>
    Array.isArray(ids) && ids.length && ids.every(id => typeof id === 'string' && /^[a-f0-9]{64}$/.test(id))));
  if (!clips.size) return;
  const toggle = document.getElementById('sound-toggle');
  const panel = document.getElementById('sound-levels');
  toggle.disabled = false;
  toggle.textContent = 'Sound';
  toggle.onclick = () => {
    panel.hidden = !panel.hidden;
    toggle.setAttribute('aria-expanded', String(!panel.hidden));
  };
  for (const key of Object.keys(levels)) {
    const label = document.createElement('label');
    const slider = document.createElement('input');
    const saved = 'aoeworld.sound.' + key;
    try {
      const value = Number(localStorage.getItem(saved) ?? NaN);
      if (value >= 0 && value <= 100) levels[key] = value;
    } catch { /* Storage is optional. */ }
    slider.type = 'range';
    slider.value = levels[key];
    slider.oninput = () => {
      levels[key] = slider.valueAsNumber;
      if (buses[key]) buses[key].gain.value = levels[key] / 100;
      try { localStorage.setItem(saved, slider.value); } catch { /* Session only. */ }
    };
    label.append(key, slider);
    panel.append(label);
  }
  document.addEventListener('click', event => {
    if (!event.isTrusted || document.hidden) return;
    try {
      if (!context) {
        context = new AudioContext();
        for (const [key, level] of Object.entries(levels)) {
          const gain = buses[key] = context.createGain();
          gain.gain.value = level / 100;
          gain.connect(key === 'Master' ? context.destination : buses.Master);
        }
      }
      if (context.state !== 'running') context.resume().catch(() => {});
      const button = event.target.closest?.('button');
      if (button) cue('Interface', ['click-' + button.id, 'click'], 90);
    } catch { /* Audio device unavailable. */ }
  }, true);
  document.addEventListener('visibilitychange', () => {
    if (!context) return;
    if (document.hidden) {
      epoch++;
      for (const voice of voices) stop(voice);
      context.suspend().catch(() => {});
    } else {
      context.resume().catch(() => {});
    }
  });
}

async function load(id, bus) {
  if (cache.has(id)) {
    const buffer = cache.get(id);
    cache.delete(id);
    cache.set(id, buffer);
    return buffer;
  }
  if (pending.has(id)) return pending.get(id);
  // Leave one decode each for an incoming reply and an urgent alert.
  if (pending.size >= 3 + priority[bus]) return;
  const request = (async () => {
    const response = await fetch('/asset-pack/sound-' + id + '.wav', { cache: 'no-store' });
    if (!response.ok || Number(response.headers.get('Content-Length')) > 384044) return;
    const data = await response.arrayBuffer();
    if (data.byteLength > 384044) return;
    const buffer = await context.decodeAudioData(data);
    if (buffer.duration > 4.01 || buffer.numberOfChannels !== 1) return;
    bytes += buffer.length * 4;
    cache.set(id, buffer);
    while (bytes > 8 * 1024 * 1024) {
      const [old, value] = cache.entries().next().value;
      cache.delete(old);
      bytes -= value.length * 4;
    }
    return buffer;
  })();
  pending.set(id, request);
  try { return await request; } finally { pending.delete(id); }
}

function stop(voice) {
  voices.delete(voice);
  voice.source.disconnect();
  voice.source.stop();
}

export const active = () => !!context && !document.hidden && levels.Master > 0;

export async function cue(bus, keys, cooldown, pan = 0, volume = 1) {
  if (!active() || !levels[bus]) return;
  const key = keys.find(k => clips.has(k));
  if (!key) return;
  const time = performance.now(), generation = epoch;
  if (time - (last.get(key) ?? -Infinity) < cooldown) return;
  last.set(key, time);
  const variants = clips.get(key), index = variant.get(key) ?? 0;
  variant.set(key, (index + 1) % variants.length);
  const reply = bus === 'Replies' ? ++latestReply : 0;
  try {
    const buffer = await load(variants[index], bus);
    if (!buffer || !active() || generation !== epoch || performance.now() - time > 600 ||
        (reply && reply !== latestReply)) return;
    for (const voice of voices) {
      if (voice.bus === bus && (reply || voice.key === key)) stop(voice);
    }
    if (bus === 'World' && [...voices].filter(v => v.bus === bus).length >= 2) return;
    if (voices.size >= 6) {
      const lowest = [...voices].sort((a, b) => priority[a.bus] - priority[b.bus])[0];
      if (priority[lowest.bus] > priority[bus]) return;
      stop(lowest);
    }
    const source = context.createBufferSource(), gain = context.createGain();
    source.buffer = buffer;
    gain.gain.value = volume;
    source.connect(gain);
    if (context.createStereoPanner) {
      const stereo = context.createStereoPanner();
      stereo.pan.value = pan;
      gain.connect(stereo).connect(buses[bus]);
    } else gain.connect(buses[bus]);
    const voice = { source, bus, key };
    source.onended = () => voices.delete(voice);
    source.start();
    voices.add(voice);
  } catch { /* Missing or undecodable effects never interrupt play. */ }
}
