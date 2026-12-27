// The admin summary of the live match: what each seat wasted and spent, per
// game minute, so the two halves of one game can be compared side by side.
const COLUMNS = [
  "march_reversals",
  "army_idle_minutes",
  "stuck_unit_minutes",
  "route_searches",
  "route_work",
  "armies_spent",
];

const format = (value) =>
  value >= 100 ? Math.round(value).toString() : value.toFixed(2);

function row(player) {
  const waste = player.waste ?? {};
  const rates = waste.per_minute ?? {};
  const tr = document.createElement("tr");
  tr.dataset.seat = String(player.id);
  const ai = player.ai ? `${player.ai_name} (${player.ai})` : "-";
  const cells = [`Seat ${player.id}`, player.kind, player.level ?? "-", ai];
  const named = cells.length;
  for (const name of COLUMNS) cells.push(format(rates[name] ?? 0));
  cells.forEach((text, index) => {
    const td = document.createElement("td");
    if (index >= named) td.dataset.column = COLUMNS[index - named];
    else if (index >= 2) td.dataset.column = index === 2 ? "level" : "ai";
    td.textContent = text;
    tr.append(td);
  });
  return tr;
}

function conquestRow(event, hz) {
  const item = document.createElement("li");
  const seconds = Math.floor(event.tick / hz);
  const time = Math.floor(seconds / 60) + ":" + String(seconds % 60).padStart(2, "0");
  const realm = `Seat ${event.id}’s`;
  const action = {
    seat: `captured ${realm} domain`,
    manager: `killed ${realm} manager`,
    king: `killed ${realm} King`,
    kingdom: `took ${realm} kingdom`,
  }[event.kind];
  item.textContent = `${time} · Seat ${event.by} ${action} at (${event.x}, ${event.y})`;
  return item;
}

export function render(summary) {
  const body = document.querySelector("#waste tbody");
  body.replaceChildren(...summary.players.map(row));
  const table = document.querySelector("#waste");
  table.hidden = false;
  document.querySelector("#conquests")?.remove();
  if (summary.conquests?.length) {
    const section = document.createElement("section");
    section.id = "conquests";
    const title = document.createElement("h2");
    title.textContent = "Conquests";
    const list = document.createElement("ol");
    list.replaceChildren(...summary.conquests.map(event => conquestRow(event, summary.conquest_tick_hz)));
    section.append(title, list);
    table.after(section);
  }
}

async function load(token) {
  const status = document.querySelector("#status");
  const response = await fetch("/admin/match", {
    headers: { "x-aoeworld-admin-token": token },
  });
  if (!response.ok) {
    status.textContent = `The server refused the summary (${response.status}).`;
    return;
  }
  status.textContent = "";
  render(await response.json());
}

document.querySelector("#login").addEventListener("submit", (event) => {
  event.preventDefault();
  const token = document.querySelector("#token").value;
  load(token).catch((error) => {
    document.querySelector("#status").textContent = String(error);
  });
});
