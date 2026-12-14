import { renderTooltip } from './tooltip-rows.js';
let tooltip, anchor, savedTitle, savedDescription;

function hide() {
  if (!anchor) return;
  tooltip.hidePopover();
  if (savedTitle && !anchor.hasAttribute('title')) anchor.title = savedTitle;
  if (savedDescription === null) anchor.removeAttribute('aria-describedby');
  else anchor.setAttribute('aria-describedby', savedDescription);
  anchor = null;
  savedTitle = '';
}

function show(button) {
  if (!button.getClientRects().length) return;
  const title = button.title || (button === anchor ? savedTitle : '');
  const detail = button.dataset.buttonDetail === 'true'
    ? button.getAttribute('aria-description') : title;
  if (!detail) return;
  if (anchor !== button) hide();
  if (!tooltip) {
    tooltip = document.createElement('div');
    tooltip.id = 'button-tooltip';
    tooltip.setAttribute('popover', 'manual');
    tooltip.setAttribute('role', 'tooltip');
  }
  if (button.dataset.tooltipCost || button.dataset.tooltipStats) renderTooltip(tooltip, detail, button.dataset.tooltipCost, button.dataset.tooltipStats);
  else tooltip.textContent = detail;
  if (!anchor) {
    const host = button.closest('dialog[open]') ?? document.body;
    if (tooltip.parentElement !== host) host.append(tooltip);
    tooltip.showPopover();
    savedDescription = button.getAttribute('aria-describedby');
    button.setAttribute('aria-describedby', [savedDescription, tooltip.id].filter(Boolean).join(' '));
  }
  anchor = button;
  savedTitle = title;
  button.removeAttribute('title');
  const box = button.getBoundingClientRect();
  const { width, height } = tooltip.getBoundingClientRect();
  const left = Math.max(8, Math.min(box.left, window.innerWidth - width - 8));
  const top = box.top >= height + 14 ? box.top - height - 6 : box.bottom + 6;
  tooltip.style.left = `${left}px`;
  tooltip.style.top = `${Math.max(8, Math.min(top, window.innerHeight - height - 8))}px`;
}

export function initButtonTooltips() {
  const controlAt = target => target instanceof Element && target.closest('button, input[type=range][data-button-detail=true]');
  document.addEventListener('pointerover', event => {
    const button = controlAt(event.target);
    if (event.pointerType !== 'touch' && button && button !== controlAt(event.relatedTarget)) show(button);
  });
  document.addEventListener('pointerout', event => {
    if (anchor && controlAt(event.target) === anchor && controlAt(event.relatedTarget) !== anchor) hide();
  });
  document.addEventListener('focusin', event => {
    const button = controlAt(event.target);
    // Detailed hints also follow focus in panels opened with the pointer.
    if (button && (button.matches(':focus-visible') || button.dataset.buttonDetail === 'true')) show(button);
  });
  document.addEventListener('focusout', event => { if (event.target === anchor) hide(); });
  document.addEventListener('click', hide, true);
  document.addEventListener('keydown', event => { if (event.key === 'Escape') hide(); });
  document.addEventListener('scroll', hide, true);
  window.addEventListener('resize', hide);
}

export function updateButtonTooltip(button, detail, title) {
  const previous = button.getAttribute('aria-description');
  const wasDetailed = button.dataset.buttonDetail === 'true';
  if (detail) button.dataset.buttonDetail = 'true';
  else if (wasDetailed) delete button.dataset.buttonDetail;
  if (anchor === button) savedTitle = title;
  else if ((title ?? '') !== button.title) button.title = title ?? '';
  if (detail && previous !== detail) button.setAttribute('aria-description', detail);
  if (anchor === button && (!button.getClientRects().length || (!title && !detail))) hide();
  else if (anchor === button && (detail ? previous !== detail : tooltip.textContent !== title)) show(button);
}
