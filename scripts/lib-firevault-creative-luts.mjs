// Creative looks operate on normalized, display-referred SDR Rec.709 only.
// They are never camera log/HDR input transforms or exposure corrections.
export const creativeLooks = Object.freeze({
  'natural-daylight': {contrast: 0.12, saturation: 1.025},
  'punchy-nightlife': {contrast: 0.27, saturation: 1.1},
});
export function gradeRgb(rgb, look) {
  const recipe = creativeLooks[look];
  if (!recipe) throw new Error('Unsupported creative look');
  if (rgb.length !== 3 || rgb.some((v) => !Number.isFinite(v) || v < 0 || v > 1))
    throw new Error('Expected normalized SDR RGB');
  // Smooth bounded contrast preserves black/white endpoints and neutral hue.
  const curved = rgb.map((v) => v + recipe.contrast * v * (1 - v) * (2 * v - 1));
  const luma = curved[0] * 0.2126 + curved[1] * 0.7152 + curved[2] * 0.0722;
  const chroma = curved.map((v) => v - luma);
  // Limit saturation by available gamut headroom instead of clipping neon channels.
  let saturation = recipe.saturation;
  for (const c of chroma) {
    if (c > 0) saturation = Math.min(saturation, (1 - luma) / c);
    if (c < 0) saturation = Math.min(saturation, -luma / c);
  }
  return chroma.map((c) => Math.max(0, Math.min(1, luma + c * saturation)));
}
export function creativeCube(look, size = 33) {
  if (!creativeLooks[look]) throw new Error('Unsupported creative look');
  if (!Number.isInteger(size) || size < 2 || size > 65) throw new Error('Invalid cube size');
  const lines = [
    `TITLE "FireVault ${look} v1 SDR Rec709"`,
    '# Creative look only. Normalize input first. Human review required.',
    `LUT_3D_SIZE ${size}`,
    'DOMAIN_MIN 0 0 0',
    'DOMAIN_MAX 1 1 1',
  ];
  for (let b = 0; b < size; b++)
    for (let g = 0; g < size; g++)
      for (let r = 0; r < size; r++)
        lines.push(
          gradeRgb(
            [r, g, b].map((v) => v / (size - 1)),
            look,
          )
            .map((v) => v.toFixed(8))
            .join(' '),
        );
  return lines.join('\n') + '\n';
}
