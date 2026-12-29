import { watching } from '/interface/spectate/request.js';
import { diplomacyMessages } from './messages.js';
import { initMatchChat } from './chat.js';
import { initDeals } from './deals.js';
import { decodeView, encodeAction } from './wire.js';
import { icon } from '/interface/ui-art.js';
import { playerLabel, scoreboard, stances } from './scoreboard.js';

const resources = ['Food', 'Wood', 'Gold', 'Stone'];
const alliedVictoryAction = 28;
const dealAction = 30;
const byId = id => document.getElementById(id);
const element = (tag, text) => {
  const node = document.createElement(tag);
  if (text !== undefined) node.textContent = text;
  return node;
};

export function initDiplomacy() {
  const panel = byId('diplomacy-panel');
  const toggle = byId('diplomacy-toggle');
  const body = byId('diplomacy-rows');
  const summary = byId('diplomacy-unknown');
  const meeting = byId('diplomacy-meeting');
  let known, meetingTimer;
  function contacts(viewer, seats, ids) {
    const met = new Map();
    if (seats.has(viewer)) met.set(viewer, seats.get(viewer));
    for (const id of ids.reverse()) {
      if (seats.has(id)) met.set(id, seats.get(id));
    }
    const count = seats.size - met.size;
    summary.textContent = count === 1 ? '1 realm still unknown' : `${count} realms still unknown`;
    const fresh = known && ids.filter(id => !known.has(id) && seats.has(id));
    if (fresh?.length) {
      meeting.textContent = `You have met ${seats.get(fresh[0]).name}${fresh.length > 1 ? ' (+' + (fresh.length - 1) + ')' : ''}`;
      (panel.open ? summary : panel).after(meeting);
      meeting.hidden = false;
      window.clearTimeout(meetingTimer);
      meetingTimer = window.setTimeout(() => { meeting.hidden = true; }, 6000);
    }
    if (!seats.size) meeting.hidden = true;
    known = seats.size ? met : undefined;
    return met;
  }
  const scores = scoreboard();
  const chat = byId('match-chat');
  const chatToggle = byId('match-chat-toggle');
  const markets = byId('minimap-allied-markets');
  const fee = byId('tribute-fee');
  const victory = byId('diplomacy-allied-victory');
  let confirmedVictory = false;
  const status = text => {
    byId('diplomacy-result').textContent = text;
    byId('match-chat-result').textContent = text;
  };
  const amount = byId('tribute-amount');
  const resource = byId('tribute-resource');
  let pending, previous = '';
  for (const [index, name] of resources.entries()) {
    const option = element('option', name);
    option.value = index;
    resource.append(option);
  }
  const updateResourceIcon = () => {
    const name = resources[Number(resource.value)].toLowerCase();
    byId('tribute-resource-icon').innerHTML = icon('resources', name, name);
  };
  resource.addEventListener('change', updateResourceIcon);
  updateResourceIcon();
  function open(dialog) {
    window.dispatchEvent(new Event('blur'));
    dialog.showModal();
    messages.refresh();
    if (dialog === panel) {
      summary.after(meeting);
      deals.opened();
    }
  }
  toggle.addEventListener('click', () => open(panel));
  chatToggle.addEventListener('click', () => {
    chatToggle.textContent = 'Chat';
    open(chat);
    matchChat.focus();
  });
  byId('scene').addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.repeat && !chatToggle.disabled
        && !document.querySelector('dialog[open]')) {
      event.preventDefault();
      chatToggle.click();
    }
  });
  byId('match-chat-close').addEventListener('click', () => chat.close());
  byId('match-chat-diplomacy').addEventListener('click', () => {
    chat.close();
    open(panel);
  });
  chat.addEventListener('close', () => {
    if (!panel.open) byId('scene').focus();
  });
  byId('diplomacy-close').addEventListener('click', () => panel.close());
  panel.addEventListener('close', () => {
    panel.after(meeting);
    byId('scene').focus();
  });

  const order = (action, code, player, count, message) => {
    if (pending) return;
    pending = { action, code, message };
    status('Sending…');
    window.aoeBuildings.command(action, code, player, count);
  };
  victory.addEventListener('change', () => {
    const enabled = victory.checked;
    if (pending) {
      victory.checked = confirmedVictory;
      return;
    }
    order(alliedVictoryAction, Number(enabled), 0, 0, `Allied Victory ${enabled ? 'enabled' : 'disabled'}.`);
  });
  const messages = diplomacyMessages(order, amount, resource, resources, panel);
  const matchChat = initMatchChat(chat, messages.noteChat);
  const deals = initDeals(panel, (player, action) => {
    // Asking for towns is a question: it waits for no result.
    if (action !== 'Seats') {
      if (pending) return;
      pending = { action: dealAction, message: action.Offer ? 'Offer sent.' : 'Answer sent.' };
      status('Sending…');
    }
    // The panel also asks while the client hands it a view, and the client
    // cannot take an order until that call has returned.
    queueMicrotask(() => window.aoeBuildings.deal?.(player, encodeAction(action)));
  });
  function row(player, stance, theirStance, offer, colour, name, hasMarket) {
    const line = element('tr');
    const label = playerLabel('th', name, player, colour);
    label.scope = 'row';
    const theirRelation = element('td', stances[theirStance] ?? '—');
    theirRelation.dataset.stance = theirStance;
    line.append(label, theirRelation);
    const relation = element('td');
    const choice = element('select');
    choice.setAttribute('aria-label', `Stance toward ${name}`);
    for (const value of [2, 1, 0]) {
      const option = element('option', stances[value]);
      option.value = value;
      choice.append(option);
    }
    choice.value = stance;
    choice.addEventListener('change', () => {
      const value = Number(choice.value);
      choice.value = stance;
      order(21, value, player, 0, value === 2 ? `Alliance offered to ${name}.` : `Stance set to ${stances[value]}.`);
    });
    relation.dataset.stance = stance;
    relation.append(choice);
    if (offer) {
      const text = offer === 1 ? 'Offer sent' : 'Accept alliance';
      const badge = offer === 1 ? element('small', text) : element('button', text);
      if (offer === 2) badge.addEventListener('click', () => order(21, 2, player, 0, `Allied with ${name}.`));
      relation.append(badge);
    }
    const tribute = element('td');
    const send = element('button', 'Send');
    send.type = 'button';
    send.disabled = !hasMarket;
    send.setAttribute('aria-label', `Send tribute to ${name}`);
    send.addEventListener('click', () => {
      if (!amount.reportValidity()) return;
      const count = amount.valueAsNumber;
      const kind = Number(resource.value);
      order(22, kind, player, count, `Sent ${count} ${resources[kind].toLowerCase()} to ${name}.`);
    });
    tribute.append(send);
    line.append(relation, tribute);
    return line;
  }

  window.aoeDiplomacy = {
    update(info, names, marks) {
      const [viewer, hasMarket, rate, width, height, alliedVictory, mayChoose] = info;
      confirmedVictory = Boolean(alliedVictory);
      victory.disabled = !mayChoose || names.length < 2;
      this.viewer = viewer;
      const key = `${info.join(',')}/${JSON.stringify(Array.from(names))}`;
      toggle.disabled = names.length < 2 || watching();
      chatToggle.disabled = names.length < 2 || watching();
      if (!names.length) {
        panel.close();
        chat.close();
        status('');
        pending = undefined;
      }
      if (key !== previous) {
        previous = key;
        victory.checked = confirmedVictory;
        fee.textContent = hasMarket ? `Tribute fee ${rate / 100}%` : 'Tribute requires a completed Market.';
        const seats = new Map();
        for (let i = 0; i < names.length; i++) {
          const [player, stance, theirStance, offer, colour] = info.subarray(7 + i * 5, 12 + i * 5);
          const realm = names[i] ?? 'Unknown realm';
          const name = player === viewer ? 'You' : realm;
          seats.set(player, { id: player, name, realm, stance, theirStance, offer, colour });
        }
        const met = contacts(viewer, seats, Array.from(info.subarray(7 + names.length * 5)));
        const rows = [...met.values()].filter(s => s.id !== viewer).map(s =>
          row(s.id, s.stance, s.theirStance, s.offer, s.colour, s.name, hasMarket));
        messages.setPlayers(viewer, seats, met);
        deals.setPlayers(viewer, met, width);
        matchChat.setPlayers(viewer, seats, met);
        byId('diplomacy-request').hidden = !rows.length;
        for (const control of panel.querySelectorAll('footer label:not(:has(#diplomacy-allied-victory)), #tribute-fee')) {
          control.hidden = !rows.length;
        }
        body.closest('.diplomacy-table').hidden = !rows.length;
        body.replaceChildren(...rows);
        scores.setPlayers(viewer, seats);
        window.dispatchEvent(new CustomEvent('aoe-seats', { detail: { viewer, seats } }));
      }
      let path = '';
      for (let i = 0; i + 2 < marks.length; i += 3) {
        const x = marks[i + 1] / width * 256;
        const y = marks[i + 2] / height * 256;
        path += `M${x} ${y - 2.5}l2.5 2.5 -2.5 2.5 -2.5 -2.5z`;
      }
      if (markets.getAttribute('d') !== path) markets.setAttribute('d', path);
    },
    scoreboard(values) {
      scores.update(values);
      // The far view names the strongest realms and spares allies from fights.
      window.dispatchEvent(new CustomEvent('aoe-scores', { detail: Array.from(values) }));
    },
    log(entries) {
      messages.log(entries);
      deals.log(entries);
    },
    deals(offers, seats, truces) { deals.update(decodeView(offers, seats, truces)); },
    pick: deals.pick,
    marks: deals.marks,
    place: deals.place,
    bindChat: matchChat.bind,
    chat: matchChat.update,
    chatResult: matchChat.result,
    name(player) { return messages.playerName(player); },
    result(accepted, unmet) {
      if (!pending) return;
      if (!accepted && pending.action === alliedVictoryAction) victory.checked = confirmedVictory;
      status(unmet ? 'You have not met that realm yet.' : accepted ? pending.message
        : pending.action === 21 && pending.code === 0 ? 'War cannot be declared while a truce runs.'
          : pending.action === 21 ? 'Diplomacy order refused. End fighting before offering an alliance.'
          : pending.action === 22 ? 'Tribute refused. Check your Market and available resources.'
            : pending.action === alliedVictoryAction ? 'Allied Victory could not be changed.'
            : pending.action === dealAction ? 'The deal was refused: something in it can no longer be given.'
            : 'This diplomatic request could not be completed.');
      pending = undefined;
    }
  };
}
