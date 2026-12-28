import { TRACKS, budget, button, element, face, seatHelp, title } from './council/parts.js';
import { ledger } from './council/ledger.js';
export { TRACKS, seatHelp };

export function palaceScreen(cancel) {
  const dialog = element('dialog');
  dialog.id = 'palace-screen';
  dialog.setAttribute('aria-labelledby', 'palace-title');
  const heading = element('h2', '', 'The Small Council');
  heading.id = 'palace-title';
  const list = element('ul', 'palace-seats');
  const roster = element('section', 'palace-roster');
  const close = button('Close', () => dialog.close());
  const profile = element('div', 'audience-profile');
  roster.append(heading, list, profile, close);
  const chat = element('section', 'audience');
  const tabs = element('div', 'council-tabs');
  const rule = element('p', 'palace-rule', 'Checking advisers…');
  const history = element('div', 'audience-history');
  history.setAttribute('role', 'log');
  const form = element('form', 'audience-send');
  const input = element('input');
  input.maxLength = 256;
  input.placeholder = 'Ask for a report or give an order';
  input.setAttribute('aria-label', 'Message');
  const send = element('button', '', 'Send');
  form.append(input, send);
  chat.append(tabs, rule, history, form);
  const book = ledger(dialog, refresh);
  dialog.append(roster, chat, book.panel);
  document.body.append(dialog);

  const drafts = new Map();
  let timer, last = '', version = 0, pending = false;
  let seats, data = { seats: {} }, selected = 'All';
  function drawSeats(previous) {
    const focus = document.activeElement;
    const active = focus.closest('.palace-seat')?.dataset.seat;
    seats.forEach((item, index) => {
      const old = previous?.[index];
      const existing = list.children[index];
      const { seat, state, note } = item;
      if (old && old.seat === seat && old.state === state &&
        old.entry?.low === item.entry?.low && old.entry?.high === item.entry?.high) {
        if (note !== old.note) existing.querySelector('.seat-note').textContent = note;
        return;
      }
      const s = data.seats[seat];
      const row = element('li', 'palace-seat');
      row.dataset.seat = seat;
      row.dataset.state = state;
      row.classList.toggle('speaking', !!s?.speaking);
      const words = element('div', 'palace-words');
      const help = seatHelp(seat);
      const label = s?.absent ? 'Absent' : s?.speaking ? 'Speaking' : s?.busy ? 'Thinking' : note;
      const name = s?.name || (s?.occupant ? TRACKS[seat].role + ' ' + s.occupant : TRACKS[seat].role);
      const line = element('p', 'palace-state', name + ' · ');
      line.append(element('span', 'seat-note', label));
      words.append(element('h3', '', title(seat)), line);
      if (state === 'seated') words.append(budget(seat, data, refresh));
      else {
        words.append(element('p', 'palace-own', help.own));
        if (state === 'training') words.append(button('Cancel training', () => cancel(item)));
        else words.append(element('p', 'palace-opens', 'Train from the Palace panel'));
      }
      row.title = help.duty + ' ' + help.own;
      row.append(face(seat, 78, state === 'vacant' ? 'vacant' : 'present'), words);
      if (existing) existing.replaceWith(row);
      else list.append(row);
    });
    if (active && !focus.isConnected) (list.querySelector('[data-seat="' + active + '"] :is(button,input)') ??
      close)?.focus({ preventScroll: true });
  }

  function drawChat() {
    tabs.replaceChildren(...['All', ...Object.keys(TRACKS)].map(seat => {
      const tab = button(seat === 'All' ? 'Whole council' : title(seat), () => {
        drafts.set(selected, input.value);
        selected = seat;
        input.value = drafts.get(seat) ?? '';
        drawChat();
        history.scrollTop = 0;
      });
      tab.className = 'quiet-button';
      tab.setAttribute('aria-pressed', seat === selected);
      return tab;
    }));
    const current = data.seats[selected];
    form.hidden = selected === 'All' ? !Object.keys(data.seats).length : !current;
    const bottom = history.scrollHeight - history.clientHeight - history.scrollTop < 5;
    const offset = history.scrollTop;
    history.replaceChildren();
    list.hidden = selected !== 'All';
    profile.hidden = !list.hidden;
    profile.replaceChildren();
    if (list.hidden) {
      const row = seats.find(s => s.seat === selected);
      profile.append(face(selected, 300, row?.state === 'vacant' ? 'vacant' : 'present'),
        element('h3', '', title(selected)), element('p', '', seatHelp(selected).duty),
        element('p', '', row?.note), budget(selected, data, refresh));
    }
    book.draw(data, selected);
    for (const [seat, s] of Object.entries(data.seats)) {
      if (selected !== 'All' && selected !== seat) continue;
      const report = element('article');
      report.append(face(seat, 52, 'present'));
      const text = element('div');
      text.append(element('h3', '', title(seat)));
      for (const line of s.history) text.append(element('p', line.startsWith('King:') ? 'royal-message' : '', line));
      if (!s.history.length) text.append(element('p', '', 'No reports yet.'));
      report.append(text);
      history.append(report);
    }
    history.scrollTop = bottom && selected === 'All' ? history.scrollHeight : offset;
  }

  function paint(next) {
    data = next;
    rule.textContent = !data.available ? 'No adviser. The server has no council connection.'
      : !Object.keys(data.seats).length ? 'Train a councillor to begin an audience.' : '';
    const key = JSON.stringify(data);
    if (key === last || dialog.querySelector('input[type=range]:active')) return;
    const active = document.activeElement;
    const scope = active.closest('.audience-profile,.audience-orders');
    const slider = scope && active.matches('input[type=range]') && active.getAttribute('aria-label');
    last = key;
    drawSeats();
    drawChat();
    if (slider) scope.querySelector('input[aria-label="' + CSS.escape(slider) + '"]')?.focus({ preventScroll: true });
  }
  async function refresh(body = {}) {
    clearTimeout(timer);
    const serial = ++version;
    try {
      const token = localStorage.getItem('aoeworld.resume-token');
      const response = await fetch('/game/council', { method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-AoeWorld-Controller-Token': token },
        body: JSON.stringify(body), signal: AbortSignal.timeout(6000) });
      if (!response.ok) throw new Error();
      const data = await response.json();
      if (serial !== version || !dialog.open) return;
      paint(data);
      if (body.text) {
        if (selected === body.seat && input.value.trim() === body.text) input.value = '';
        if (drafts.get(body.seat)?.trim() === body.text) drafts.delete(body.seat);
      }
    } catch {
      if (serial === version) rule.textContent = 'Council unavailable. Check your connection.';
    } finally {
      if (serial === version && dialog.open) {
        pending = send.disabled = false;
        timer = setTimeout(refresh, 2000);
      }
    }
  }
  form.onsubmit = event => {
    event.preventDefault();
    if (!input.value.trim() || pending) return;
    pending = send.disabled = true;
    refresh({ seat: selected, text: input.value.trim() });
  };
  dialog.addEventListener('close', () => {
    version++;
    clearTimeout(timer);
    drafts.clear();
    input.value = last = '';
    selected = 'All';
    data = { seats: {} };
    rule.textContent = 'Checking advisers…';
  });
  return {
    open() {
      if (!seats || dialog.open) return;
      dialog.showModal();
      drawSeats();
      drawChat();
      refresh();
    },
    update(next) {
      const previous = seats;
      seats = next;
      if (!dialog.open) return;
      if (!next) dialog.close();
      else if (next.some((s, i) => s.note !== previous[i].note || s.entry?.low !== previous[i].entry?.low ||
        s.entry?.high !== previous[i].entry?.high)) {
        drawSeats(previous);
        if (next.some((s, i) => s.seat === selected && s.note !== previous[i].note)) drawChat();
      }
    },
  };
}
