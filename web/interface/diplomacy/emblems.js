export function showEmblem(image, civilisation) {
  const src = civilisation?.emblem || null;
  if (image.getAttribute('src') === src) return;
  image.hidden = src === null;
  if (src) image.src = src;
  else image.removeAttribute('src');
}

export function civilisationEmblem(civilisation) {
  const image = Object.assign(document.createElement('img'), {
    alt: '', className: 'civilisation-emblem', hidden: true,
  });
  image.addEventListener('error', () => { image.hidden = true; });
  showEmblem(image, civilisation);
  return image;
}
