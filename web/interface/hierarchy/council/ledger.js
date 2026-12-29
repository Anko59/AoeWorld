import { medallion } from '../medallion.js';
import { budget, button, element, seatHelp, title } from './parts.js';

const isAsk = o => ['asks', 'asks the King'].includes(o.status);

export function ledger(dialog, refresh) {
  const panel = element('section', 'royal-ledger');
  const tabs = element('div', 'council-tabs');
  const body = element('div', 'audience-orders');
  panel.append(tabs, body);
  let page = 'Asks the King';

  function table(entries) {
    const list = element('table', 'council-orders');
    for (const { seat, o } of entries) {
      const row = list.insertRow();
      const status = isAsk(o) ? 'asks the King' : o.status;
      row.dataset.status = status.split(':')[0];
      row.insertCell().append(medallion(seat, 22));
      const goal = o.goal === 'market' ? (o.buy ? 'buy' : 'sell') : o.goal.replaceAll('_', ' ');
      const order = [goal, o.amount || '', o.item, o.place].filter(Boolean).join(' ');
      const cell = row.insertCell();
      const jump = () => {
        if (!o.target) return;
        dialog.close();
        window.aoeNavigation?.views?.go(o.target[0] + .5, o.target[1] + .5);
      };
      if (o.target) {
        const link = button(order, jump);
        link.className = 'quiet-button';
        cell.append(link);
        row.onclick = e => { if (!e.target.closest('button')) jump(); };
        row.title = 'Show on map';
      } else cell.append(order);
      cell.append(element('small', '', o.actor || title(seat)));
      const state = row.insertCell();
      state.append(element('span', 'order-state', status));
      row.insertCell().textContent = '#' + o.id;
      const act = (key, text) => state.append(button(text, () => refresh({ seat, [key]: o.id })));
      if (isAsk(o)) {
        cell.append(element('small', '', o.cost.join(' / ') + ' food, wood, gold, stone'));
        act('approve', 'Approve');
        act('cancel', 'Refuse');
      } else if (status === 'held by the King' || status === 'queued') {
        if (status !== 'queued') act('release', 'Release');
        act('cancel', 'Cancel');
      }
    }
    return list;
  }

  function draw(data, selected = 'All') {
    tabs.hidden = selected !== 'All';
    if (tabs.hidden) {
      const seat = data.seats[selected];
      body.replaceChildren(element('h3', '', 'Orders'));
      body.append(seat?.orders.length ? table(seat.orders.map(o => ({ seat: selected, o }))) :
        element('p', '', 'No orders yet.'));
      body.append(element('h3', '', 'Managers'));
      for (const m of seat?.managers ?? []) body.append(element('p', 'manager-report', m));
      if (!seat?.managers?.length) body.append(element('p', '', seatHelp(selected).own));
      return;
    }
    const entries = Object.entries(data.seats).flatMap(([seat, s]) => s.orders.map(o => ({ seat, o })))
      .sort((a, b) => b.o.id - a.o.id);
    const asks = entries.filter(({ o }) => isAsk(o));
    tabs.replaceChildren(...['Asks the King', 'Orders', 'Treasury'].map(name => {
      const tab = button(name === 'Asks the King' ? name + ' (' + asks.length + ')' : name,
        () => { page = name; draw(data); });
      tab.className = 'quiet-button';
      tab.setAttribute('aria-pressed', page === name);
      return tab;
    }));
    const first = body.scrollTop;
    body.replaceChildren();
    if (page === 'Treasury') {
      const reserve = element('button', '', 'Manager reserve');
      reserve.dataset.openReserve = '';
      body.append(reserve, element('p', '', 'Each seat can spend its share of the stock above the reserve. More needs your approval.'));
      for (const seat of Object.keys(data.seats)) {
        const label = budget(seat, data, refresh);
        body.append(element('h3', '', title(seat)), label, element('small', '', label.title));
      }
    } else if (page === 'Orders') {
      body.append(entries.length ? table(entries) : element('p', '', 'No orders yet.'));
    } else {
      if (!asks.length) body.append(element('p', '', 'No requests await your seal.'));
      for (const entry of asks) {
        const card = element('article');
        card.append(element('h3', '', title(entry.seat)), table([entry]));
        body.append(card);
      }
      const rest = entries.filter(({ o }) => !isAsk(o));
      if (rest.length) body.append(element('h3', '', 'Order history'), table(rest));
    }
    body.scrollTop = first;
  }
  return { panel, draw };
}
