// Presentation only. Never change source paths, asset IDs, or import receipts.
export function footageName(value) {
  const original = typeof value === 'string' ? value : '';
  let name = original.replace(/\.(mp4|mov|mkv|webm|m4v|avi|mts|m2ts)$/i, '');
  name = name.replace(
    /^(?:[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}|[a-f0-9]{20,64})[-_]/i,
    '',
  );
  const dji = name.match(/^DJI_(\d{4})(\d{2})(\d{2})(\d{2})(\d{2})(\d{2})_(\d+)(?:_[A-Z])?$/i);
  if (dji)
    return `DJI · ${dji[1]}-${dji[2]}-${dji[3]} · ${dji[4]}:${dji[5]}:${dji[6]} · Take ${dji[7]}`;
  if (/^C\d{4,}$/i.test(name)) return `Camera clip · ${name.toUpperCase()}`;
  if (/^IMG_\d+$/i.test(name)) return `Camera clip · ${name.replace('_', ' ')}`;
  name = name
    .replace(/private[-_ ]review/gi, 'Review')
    .replace(/[_-]+/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
  name = name
    .replace(/\bfynite(?:40)?\b/gi, 'Fynite')
    .replace(/\broadrunners?\b/gi, 'RoadRunners')
    .replace(/\bfy[. ]?jude\b/gi, 'FYJude');
  return name.replace(/\b[a-z]/g, (c) => c.toUpperCase()) || original || 'Untitled footage';
}
