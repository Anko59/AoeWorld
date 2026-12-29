const byId = id => document.getElementById(id);
const replyable = kind => kind < 4 || kind === 11;
const key = (lo, hi) => `${hi}:${lo}`;
const requests = [
  ['ally', 'Agree to an alliance'],
  ['neutral', 'Agree to neutrality'],
  ['tribute', 'Send resources'],
  ['attack', 'Attack a player'],
  ['defend', 'Defend this view'],
  ['hold', 'Hold your next offensive'],
  ['challenge', 'Challenge a rival'],
];

function options(select, values) {
  const previous = select.value;
  select.replaceChildren(...values.map(([value, text]) => new Option(text, value)));
  if (values.some(([value]) => String(value) === previous)) select.value = previous;
}

export function diplomacyMessages(order, amount, resource, resources, panel) {
  const form = byId('diplomacy-request');
  const recipient = byId('diplomacy-recipient');
  const request = byId('diplomacy-kind');
  const attackTarget = byId('diplomacy-target');
  const list = byId('diplomacy-log');
  const notice = byId('diplomacy-notice');
  const chat = byId('match-chat'), chatList = byId('match-chat-log');
  const chatToggle = byId('match-chat-toggle');
  let viewer, seats = new Map(), players = new Map(), entries = [], previous = '', last, timer, unread = 0;

  function choices() {
    const recipientId = Number(recipient.value);
    const allies = players.get(recipientId)?.stance === 2;
    const targets = [...players].filter(([id, player]) =>
      id !== viewer && id !== recipientId && player.stance !== 2);
    options(request, requests.filter(([kind]) =>
      kind === 'attack' ? allies && targets.length : kind === 'challenge' ? !allies : !['defend', 'tribute', 'hold'].includes(kind) || allies));
    options(attackTarget, targets.map(([id, player]) => [id, player.name]));
    byId('diplomacy-target-label').hidden = request.value !== 'attack';
  }

  recipient.addEventListener('change', choices);
  request.addEventListener('change', choices);
  form.addEventListener('submit', event => {
    event.preventDefault();
    const player = Number(recipient.value);
    if (recipient.value === '') return;
    const code = { neutral: 1, ally: 2, attack: 3, defend: 4, tribute: 5, challenge: 9, hold: 10 }[request.value];
    if (code === undefined) return;
    let count = 0;
    if (code === 5) {
      if (!amount.reportValidity()) return;
      count = amount.valueAsNumber;
    } else if (code === 3) {
      count = Number(attackTarget.value);
    }
    order(23, code === 5 ? code + Number(resource.value) : code, player, count, 'Request sent.');
  });

  function name(player) {
    return seats.get(player)?.name ?? 'Unknown realm';
  }

  function requestText([,,,, kind, detail, extra]) {
    switch (kind) {
      case 11: return 'Hold your next offensive.';
      case 0: return ['Declare hostility', 'Agree to neutrality', 'Agree to an alliance'][detail];
      case 1: return `Send ${extra} ${resources[detail].toLowerCase()}`;
      case 2: return `Attack ${name(detail)}`;
      case 3: return `We are under attack. Help defend (${detail}, ${extra}).`;
      case 7: return 'Our scouts have sighted your forces.';
      case 8: return 'We offer you an alliance.';
      case 9: return ['We declare war.', 'We are now neutral.', 'We are now allies.'][detail];
      case 10: return `Sent ${extra} ${resources[detail].toLowerCase()} in tribute.`;
      default: return '';
    }
  }

  // `from` is the realm that acted, or made the offer that lapsed.
  function dealText(from, to, outcome) {
    const mine = from === viewer;
    const who = mine ? 'You' : name(from);
    const other = to === viewer ? 'you' : name(to);
    const theirs = to === viewer ? 'your' : `${name(to)}’s`;
    const verb = (yours, their) => `${who} ${mine ? yours : their}`;
    return [
      `${verb('offer', 'offers')} a deal to ${other}.`,
      `${verb('make', 'makes')} a counter-offer to ${other}.`,
      `${verb('accept', 'accepts')} ${theirs} deal.`,
      `${verb('refuse', 'refuses')} ${theirs} deal.`,
      `${verb('withdraw', 'withdraws')} the offer to ${other}.`,
      `${mine ? 'Your' : `${who}’s`} offer to ${other} has lapsed.`,
      `The deal between ${mine ? 'you' : who} and ${other} can no longer be kept.`,
    ][outcome];
  }

  function text(entry, requestsById) {
    const [,, from, to, kind, detail, extra] = entry;
    if (kind === 6) {
      const won = to === viewer ? 'You' : name(to);
      const lost = from === viewer ? 'your' : name(from) + '’s';
      return [
        `${won} captured ${lost} seat and domain.`,
        `${won} killed ${lost} manager.`,
        `${won} killed ${lost} King.`,
        `${won} took ${lost} kingdom.`,
      ][detail];
    }
    if (kind === 16) return dealText(from, to, extra);
    let body = requestText(entry);
    if (kind === 4 || kind === 5) {
      body = kind === 4 ? 'Accepted' : 'Declined';
      const original = requestsById.get(key(detail, extra));
      if (original) body += ` · ${requestText(original)}`;
    }
    return `${name(from)} → ${name(to)}: ${body}`;
  }

  function render() {
    const requestsById = new Map(entries.filter(row => replyable(row[4])).map(row => [key(row[0], row[1]), row]));
    const targets = [[panel, list], [chat, chatList]].filter(([dialog]) => dialog.open);
    if (!targets.length) return requestsById;
    const answered = new Set(entries.filter(row => row[4] === 4 || row[4] === 5).map(row => key(row[5], row[6])));
    const make = entry => {
      const [lo, hi, from, to, kind] = entry;
      const li = document.createElement('li');
      const sentence = document.createElement('span');
      sentence.textContent = text(entry, requestsById);
      li.append(sentence);
      function add(label, callback) {
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = label;
        button.addEventListener('click', callback);
        li.append(button);
      }
      if (to === viewer && replyable(kind) && !answered.has(key(lo, hi))) {
        add('Accept', () => order(24, 1, lo, hi, 'Reply sent.'));
        add('Decline', () => order(24, 0, lo, hi, 'Reply sent.'));
      } else if (to === viewer && kind === 8 && players.get(from)?.offer === 2
          && !entries.some(other => other[2] === from && other[4] === 8 && newer(other, entry))) {
        add('Accept alliance', () => order(21, 2, from, 0, `Allied with ${name(from)}.`));
      }
      return li;
    };
    for (const [, target] of targets) {
      const atEnd = target.scrollHeight - target.scrollTop - target.clientHeight < 32;
      target.replaceChildren(...entries.map(make));
      if (atEnd) target.scrollTop = target.scrollHeight;
    }
    return requestsById;
  }

  function newer(entry, old) {
    return !old || entry[1] > old[1] || (entry[1] === old[1] && entry[0] > old[0]);
  }

  chat.addEventListener('close', () => { unread = 0; });
  chatToggle.addEventListener('click', () => { unread = 0; });

  function noteChat(count) {
    unread += count;
    chatToggle.textContent = `Chat (${unread})`;
  }

  return {
    playerName: name,
    refresh: render,
    noteChat,
    setPlayers(local, roster, met) {
      viewer = local;
      seats = roster;
      players = met;
      options(recipient, [...players].filter(([id]) => id !== viewer).map(([id, player]) => [id, player.name]));
      choices();
      if (!players.size) {
        last = undefined;
        unread = 0;
        chatToggle.textContent = 'Chat';
        notice.hidden = true;
        window.clearTimeout(timer);
      }
      render();
    },
    log(values) {
      const encoded = JSON.stringify(values);
      if (encoded === previous) return;
      previous = encoded;
      entries = values;
      const requestsById = render();
      const incoming = entries.filter(entry => entry[3] === viewer && newer(entry, last));
      last = entries.at(-1);
      if (!incoming.length || chat.open || panel.open && incoming.every(entry => entry[4] !== 6)) return;
      noteChat(incoming.length);
      const latest = incoming.at(-1);
      const line = text(latest, requestsById);
      notice.textContent = incoming.length === 1 ? line : `${line} (+${incoming.length - 1} in chat)`;
      notice.hidden = false;
      window.clearTimeout(timer);
      timer = window.setTimeout(() => { notice.hidden = true; }, 8_000);
    },
  };
}
