const readable = (value) => value.replaceAll('-', ' ');
export function finishingLabel(report) {
  return `${report.normalization ? `Normalized: ${report.normalization.method} · ` : ''}Color: ${readable(report.color.status)} · Stabilization: ${readable(report.stabilization.status)} · Human review required`;
}
export function progressLabel(job) {
  return `${readable(job.stage || job.status)}${Number.isFinite(job.percent) ? ` · ${job.percent}%` : ''}`;
}
