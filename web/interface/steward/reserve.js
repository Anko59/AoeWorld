// The same realm treasury opens from the resource bar, offices and Palace.
const names = ['Wood', 'Food', 'Gold', 'Stone'];
const amount = n => n.toLocaleString('en-US');

export function initReserve() {
  const panel = document.createElement('dialog');
  panel.id = 'manager-reserve';
  panel.setAttribute('aria-labelledby', 'reserve-title');
  panel.innerHTML = `
    <header><h2 id="reserve-title">Manager reserve</h2>
      <button type="button" aria-label="Close reserve">Close</button></header>
    <p>Keep part of each resource’s highest stock for your own orders.</p>
    <label>Share of each peak <input type="range" min="0" max="100" step="1" aria-label="Reserve share">
      <output></output></label>
    <table><thead><tr><th>Resource</th><th>Peak</th><th>In stock</th><th>Reserved</th><th>Available</th></tr></thead>
      <tbody></tbody></table>
    <footer><button type="button">Keep today's stock</button>
      <span>Hold these amounts until you select a share.</span></footer>
    <p>Managers pay for farms, houses and repairs before reinforcing armies. Your orders and the defence of a town under attack can use the reserve.</p>`;
  document.body.append(panel);
  const input = panel.querySelector('input'), output = panel.querySelector('output');
  const rows = names.map(name => {
    const row = panel.querySelector('tbody').insertRow();
    row.innerHTML = '<th><svg class="icon" aria-hidden="true"><use href="/interface/icons.svg#' +
      name.toLowerCase() + '"></use></svg>' + name + '</th><td></td><td></td><td></td><td></td>';
    return row;
  });
  const wait = document.createElement('button');
  wait.id = 'reserve-wait';
  wait.hidden = true;
  wait.dataset.openReserve = '';
  document.getElementById('top-bar').append(wait);
  const open = () => panel.showModal();
  for (const name of names) {
    const counter = document.getElementById('counter-' + name.toLowerCase());
    counter.dataset.openReserve = '';
    counter.setAttribute('role', 'button');
    counter.onkeydown = e => {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); open(); }
    };
  }
  document.addEventListener('click', e => {
    if (e.target.closest('[data-open-reserve]')) open();
  });
  panel.querySelector('header button').onclick = () => panel.close();
  const send = value => window.aoeBuildings?.command?.(18, 15, value);
  let editing = false;
  input.oninput = () => { editing = true; output.value = input.value + '%'; };
  input.onchange = () => { editing = false; send(Number(input.value)); };
  // The thumb rests at 10 in fixed mode. Clicking there fires no change.
  input.onclick = () => { if (output.value === 'Fixed') send(Number(input.value)); };
  panel.onclose = () => { editing = false; };
  panel.querySelector('footer button').onclick = () => send(101);
  return (share, peaks, kept, waiting, stock) => {
    const blocked = names.filter((_, i) => waiting[i]);
    wait.hidden = blocked.length === 0;
    const message = 'Managers waiting · ' + blocked.join(', ') + ' in reserve';
    if (wait.textContent !== message) wait.textContent = message;
    if (!editing) {
      const value = share < 0 ? 10 : share;
      if (Number(input.value) !== value) input.value = value;
      const label = share < 0 ? 'Fixed' : share + '%';
      if (output.value !== label) output.value = label;
      input.setAttribute('aria-valuetext', label);
    }
    rows.forEach((row, i) => {
      row.classList.toggle('waiting', Boolean(waiting[i]));
      const values = [peaks[i], stock[i], kept[i], Math.max(0, stock[i] - kept[i])];
      values.forEach((n, j) => {
        const cell = row.cells[j+1], value = amount(n);
        if (cell.textContent !== value) cell.textContent = value;
      });
    });
  };
}
