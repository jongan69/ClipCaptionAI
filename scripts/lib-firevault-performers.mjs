// Join only verified VM receipts to available edited media; never invent a download.
export function reviewPerformers(clips, metrics) {
  const byId = new Map((clips.clips ?? []).map((clip) => [clip.id, clip]));
  function project(rows = []) {
    return rows.slice(0, 20).flatMap((row) => {
      if (!/^\d{15,25}$/.test(row.postId) || !Number.isSafeInteger(row.views) || row.views < 0)
        return [];
      const clip = byId.get(row.clipId);
      const url = `https://www.tiktok.com/@${clips.autoPostAccount}/video/${row.postId}`;
      if (row.url !== url) return [];
      const matched =
        clip?.publishing?.visibilityVerified === true &&
        clip.publishing.account === clips.autoPostAccount &&
        clip.publishing.url === url;
      const available =
        matched &&
        clip.status === 'completed' &&
        !clip.mediaRemovedAt &&
        !clip.librarySource &&
        clip.preview === `/api/clips/${clip.id}/video`;
      return [
        {
          ...row,
          title: matched ? clip.name : `TikTok ${row.postId}`,
          studio: matched
            ? `https://clips.bartendor.com/studio?clip=${encodeURIComponent(clip.id)}`
            : null,
          download: available ? `https://clips.bartendor.com${clip.preview}` : null,
        },
      ];
    });
  }
  if (!/^[A-Za-z0-9_.]{1,64}$/.test(clips.autoPostAccount ?? '')) return null;
  const leaders = metrics.formatTest?.leaders;
  if (!leaders) return null;
  return {lifetime: project(leaders.lifetime), at72Hours: project(leaders.at72Hours)};
}
