import { answers, cue } from '../sound/mixer.js';
import { tauntLabel, tauntOptions } from './taunts.js';

export function initMatchChat(dialog, notify) {
  const form = document.getElementById('match-chat-compose');
  const audience = document.getElementById('match-chat-audience');
  const input = document.getElementById('match-chat-message');
  const submit = document.getElementById('match-chat-submit');
  const slash = document.getElementById('match-chat-slash');
  const taunts = document.getElementById('match-chat-taunt');
  const voices = document.getElementById('match-chat-voices');
  const log = document.getElementById('match-chat-text');
  const status = document.getElementById('match-chat-result');
  let send, pending, lastId, received = false, viewer, roster = new Map();
  let rows = [];

  taunts.append(...tauntOptions());
  taunts.addEventListener('change', () => {
    if (!taunts.value) return;
    input.value = `/${taunts.value}`;
    taunts.value = '';
    input.focus();
  });
  voices.addEventListener('change', () => {
    if (!voices.checked) window.speechSynthesis?.cancel();
  });

  function name(id) { return roster.get(id)?.name ?? 'Unknown realm'; }
  function speak(code) {
    if (!voices.checked || !code) return;
    const recorded = ['taunt-' + code];
    if (answers(recorded)) return void cue('Replies', recorded, 300);
    const speaker = window.speechSynthesis;
    if (!speaker) return;
    const voice = speaker.getVoices().find(voice => voice.localService && voice.lang.startsWith('en'));
    if (!voice) return;
    const line = new SpeechSynthesisUtterance(tauntLabel(code));
    line.voice = voice;
    speaker.cancel();
    speaker.speak(line);
  }
  function render() {
    if (!dialog.open) return;
    const atEnd = log.scrollHeight - log.scrollTop - log.clientHeight < 32;
    log.replaceChildren(...rows.map(([, , from, channel, target, code, text]) => {
      const item = document.createElement('li');
      const route = channel === 0 ? 'Allies' : channel === 2 ? 'Everyone' : name(target);
      const body = code ? `${code} · ${tauntLabel(code)}` : text;
      item.textContent = `${name(from)} → ${route}: ${body}`;
      return item;
    }));
    if (atEnd) log.scrollTop = log.scrollHeight;
  }
  form.addEventListener('submit', event => {
    event.preventDefault();
    if (pending !== undefined || !send || !input.value.trim()) return;
    pending = input.value;
    submit.disabled = true;
    status.textContent = '';
    const choice = audience.value;
    const channel = choice === 'allies' ? 0 : choice === 'everyone' ? 2 : 1;
    send(channel, channel === 1 ? Number(choice) : 0, pending, slash.checked);
    input.focus();
  });

  return {
    bind(callback) { send = callback; },
    focus() { render(); input.focus(); },
    setPlayers(local, seats, met) {
      viewer = local;
      roster = seats;
      const previous = audience.value;
      const players = [...met].filter(([id]) => id !== viewer).map(([id, player]) =>
        new Option(player.name, String(id)));
      audience.replaceChildren(new Option('Allies', 'allies'), new Option('Everyone', 'everyone'), ...players);
      if ([...audience.options].some(option => option.value === previous)) audience.value = previous;
      if (!roster.size) {
        input.value = '';
        pending = undefined;
        lastId = undefined;
        received = false;
        submit.disabled = false;
      }
      render();
    },
    update(entries) {
      const newer = ([low, high]) => !lastId || high > lastId[1] || (high === lastId[1] && low > lastId[0]);
      const incoming = entries.filter(row => row[2] !== viewer && newer(row));
      if (received) speak(entries.findLast(row => row[5] && newer(row))?.[5]);
      rows = entries;
      lastId = rows.at(-1)?.slice(0, 2);
      received = Boolean(roster.size);
      render();
      if (incoming.length && !dialog.open) notify(incoming.length);
    },
    result(accepted, unmet) {
      if (pending === undefined) return;
      submit.disabled = false;
      if (accepted && input.value === pending) input.value = '';
      if (!accepted) status.textContent = unmet ? 'You have not met that realm yet.' : 'Message refused. Check the recipient and message length.';
      pending = undefined;
    },
  };
}
