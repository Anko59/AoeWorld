// The parchment slip shown while a stack is hovered (Task #1996): the kind's
// stat seal, its share of the selection's record, "94% health · 1 hurt" and
// the click rules. One popover for the whole panel, refreshed in place when
// the stack under the pointer is repainted.
import { escapeMarkup } from '/interface/selection-grid.js';
import { healthPercent } from './model.js';
import { renderSeal } from '/interface/selection/stat-seal.js';

const number = new Intl.NumberFormat('en');
const RULES = 'Click: select only these · Shift: remove · Ctrl: only the hurt ones · Alt: split into own group';
const CLASS_RULES = 'Click: unfold the types of this class';

export function bindSlip(container, stacks) {
  let slip, anchor, record = null;

  const key = button => button.dataset.stackKind ?? (button.dataset.class ? 'class:' + button.dataset.class : '');

  function body(stack, label) {
    const hurt = stack.hurt ? ` · ${stack.hurt} hurt` : '';
    const lines = [`<li>${healthPercent(stack)}% health${hurt}</li>`];
    if (stack.members) {
      lines.push(...stack.members.slice(0, 6).map(member => `<li>${escapeMarkup(member.name)} ×${member.count}</li>`));
    } else {
      const entry = record?.byKind?.get(stack.kind), total = record;
      if (entry) {
        const share = total?.kills ? ` (${Math.round(100 * entry.kills / total.kills)}% of the record)` : '';
        lines.unshift(`<li>${number.format(entry.kills)} kills${share}</li>`,
          `<li>${number.format(Math.round(entry.dealt))} dealt</li>`, `<li>${number.format(Math.round(entry.taken))} taken</li>`);
      }
    }
    const seal = stack.members ? '' : `<div class="slip-seal">${renderSeal(stack.sample)}</div>`;
    return `<h3>${escapeMarkup(label)} ×${stack.count}</h3><div class="slip-body">${seal}<ul>${lines.join('')}</ul></div>`
      + `<p class="slip-rules">${stack.members ? CLASS_RULES : RULES}</p>`;
  }

  function place(button) {
    const box = button.getBoundingClientRect(), { width, height } = slip.getBoundingClientRect();
    const left = Math.max(8, Math.min(box.left + box.width / 2 - width / 2, innerWidth - width - 8));
    const top = box.top >= height + 10 ? box.top - height - 6 : box.bottom + 6;
    slip.style.left = `${left}px`;
    slip.style.top = `${Math.max(8, top)}px`;
  }

  function show(button) {
    const stack = stacks().get(key(button));
    if (!stack) return;
    if (!slip) {
      slip = document.createElement('div');
      slip.id = 'stack-slip';
      slip.setAttribute('popover', 'manual');
      slip.setAttribute('role', 'tooltip');
      document.body.append(slip);
    }
    slip.innerHTML = body(stack, stack.members ? stack.label : stack.name);
    if (!anchor) slip.showPopover();
    anchor = button;
    place(button);
  }

  function hide() {
    if (!anchor) return;
    anchor = null;
    slip.hidePopover();
  }

  container.addEventListener('pointerover', event => {
    const button = event.target.closest('.army-stack');
    if (button && event.pointerType !== 'touch' && button !== anchor) show(button);
  });
  container.addEventListener('pointerout', event => {
    if (anchor && !event.relatedTarget?.closest?.('.army-stack')) hide();
  });
  container.addEventListener('pointerleave', hide);

  return {
    // The stacks were rewritten under the pointer: follow the new node, or close.
    refresh() {
      if (!anchor) return;
      const name = key(anchor);
      const next = [...container.querySelectorAll('.army-stack')].find(button => key(button) === name);
      if (next && next.matches(':hover')) show(next); else hide();
    },
    record(next) {
      if (!next) { record = null; return; }
      record = next;
    },
  };
}
