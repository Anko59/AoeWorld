// One listener per page. Only the optional private pack can name clips.
import { buttonCues } from './buttons.js';

const levels = { Master: 75, Replies: 90, World: 100, Interface: 80, Alerts: 90 };
const priority = { World: 0, Interface: 1, Replies: 2, Alerts: 3 };
const CACHE_BYTES = 16 * 1024 * 1024; // decoded: four bytes a sample
const DECODED_SECONDS = 8; // a longer clip plays while it loads
const voices = new Set(), cache = new Map(), pending = new Map();
const buses = {}, last = new Map(), variant = new Map();
let listName, list, asking, context, epoch = 0, latestReply = 0, bytes = 0;

/** `name` is the pack's sound list; nothing of it loads before the first click. */
export function installSounds(name) {
  if (typeof name !== 'string' || !/^sounds-[a-f0-9]{32}\.json$/.test(name) || !window.AudioContext) return;
  listName = name;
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
      if (!context) unlock();
      if (!list && !asking) askList();
      if (context.state !== 'running') context.resume().catch(() => {});
      const button = event.target.closest?.('button');
      if (button) cue('Interface', buttonCues(button), 90);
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

function unlock() {
  context = new AudioContext();
  for (const [key, level] of Object.entries(levels)) {
    const gain = buses[key] = context.createGain();
    gain.gain.value = level / 100;
    gain.connect(key === 'Master' ? context.destination : buses.Master);
  }
}

// A failed answer is asked for again at the next click.
function askList() {
  asking = true;
  fetch('/asset-pack/' + listName).then(response => response.ok ? response.json() : null)
    .then(data => { if (data?.clips && data.sets && data.cues && data.units) list = data; })
    .catch(() => {}).finally(() => { asking = false; });
}

/** The clips of the first key the pack answers. A key is a name or [unit, field];
 *  spoken sets hold one voice for each civilisation. */
export function choose(list, keys, civ) {
  for (const key of keys) {
    const at = Array.isArray(key)
      ? (list.units[key[0] + ':' + civ] ?? list.units[key[0]])?.[key[1]] : list.cues[key];
    const set = list.sets[at];
    const clips = Array.isArray(set) ? set : set?.[civ] ?? set?.Britons;
    if (clips?.length) return { id: at + ':' + (Array.isArray(set) ? '' : civ), clips };
  }
}

async function load(file, bus) {
  if (cache.has(file)) {
    const buffer = cache.get(file);
    cache.delete(file);
    cache.set(file, buffer);
    return buffer;
  }
  if (pending.has(file)) return pending.get(file);
  // Leave one decode each for an incoming reply and an urgent alert.
  if (pending.size >= 3 + priority[bus]) return;
  const request = (async () => {
    const response = await fetch('/asset-pack/' + file);
    if (!response.ok) return;
    const buffer = await context.decodeAudioData(await response.arrayBuffer());
    const size = clip => clip.length * clip.numberOfChannels * 4;
    bytes += size(buffer);
    cache.set(file, buffer);
    while (bytes > CACHE_BYTES && cache.size > 1) {
      const [old, value] = cache.entries().next().value;
      cache.delete(old);
      bytes -= size(value);
    }
    return buffer;
  })();
  pending.set(file, request);
  try { return await request; } finally { pending.delete(file); }
}

function stop(voice) {
  voices.delete(voice);
  voice.source.disconnect();
  if (voice.media) voice.media.pause();
  else voice.source.stop();
}

export const active = () => !!context && !document.hidden && levels.Master > 0;
/** Whether the pack has a clip for one of the keys. */
export const answers = keys => active() && !!list && !!choose(list, keys);
/** For tests and the memory figure: what is decoded and what sounds now. */
export const usage = () => ({ bytes, clips: cache.size, voices: voices.size });

function open(file, buffer) {
  if (buffer) {
    const source = context.createBufferSource();
    source.buffer = buffer;
    return { source, ends: source, start: () => source.start() };
  }
  const media = new Audio('/asset-pack/' + file);
  return { source: context.createMediaElementSource(media), media, ends: media, start: () => media.play() };
}

/** Resolves to true once the sound plays. `place`: a death or a falling building has its own. */
export async function cue(bus, keys, cooldown, { pan = 0, volume = 1, civ, place } = {}) {
  if (!list || !active() || !levels[bus]) return;
  const chosen = choose(list, keys, civ);
  if (!chosen) return;
  const { id: key, clips } = chosen;
  const time = performance.now(), generation = epoch;
  if (time - (last.get(key) ?? -Infinity) < cooldown) return;
  last.set(key, time);
  const index = variant.get(key) ?? 0;
  variant.set(key, (index + 1) % clips.length);
  const [file, loudness, seconds] = list.clips[clips[index]];
  const reply = bus === 'Replies' ? ++latestReply : 0;
  try {
    const long = seconds > DECODED_SECONDS;
    const buffer = long ? null : await load(file, bus);
    if ((!buffer && !long) || !active() || generation !== epoch || performance.now() - time > 600 ||
        (reply && reply !== latestReply)) return;
    // The world has two places, and one more each for a death and a falling building:
    // a long cry keeps nobody else out, and a second one waits.
    const others = () => [...voices].filter(v => v.bus === bus && v.place === place);
    if (place === 'death' && others().length) return;
    for (const voice of voices) {
      if (voice.bus === bus && (reply || voice.key === key || (place && voice.place === place))) stop(voice);
    }
    if (bus === 'World' && !place && others().length >= 2) return;
    if (voices.size >= 6) {
      const rank = v => v.place === 'collapse' ? priority.Replies : priority[v.bus];
      const lowest = [...voices].sort((a, b) => rank(a) - rank(b))[0];
      if (rank(lowest) > rank({ bus, place })) return;
      stop(lowest);
    }
    const { start, ends, ...voice } = open(file, buffer), gain = context.createGain();
    Object.assign(voice, { bus, key, place });
    gain.gain.value = volume * loudness;
    voice.source.connect(gain);
    if (context.createStereoPanner) {
      const stereo = context.createStereoPanner();
      stereo.pan.value = pan;
      gain.connect(stereo).connect(buses[bus]);
    } else gain.connect(buses[bus]);
    const done = () => voices.delete(voice);
    ends.onended = ends.onerror = done;
    voices.add(voice);
    try { await start(); } catch { done(); return; }
    return true;
  } catch { /* Missing or undecodable effects never interrupt play. */ }
}
