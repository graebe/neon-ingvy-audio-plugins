// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*
 * Make one Markdown file read correctly in two places.
 *
 * The content files live in the repository and are written to be read on
 * GitHub, so their links are relative paths between repository files:
 * ../ui/README.md, ../../docs/media/x.png, cmake/Schwung.cmake. Rendered on
 * this site, every one of those 404s -- and silently, because a broken link
 * looks exactly like a working one until it is clicked.
 *
 * So each is rewritten to the thing it means HERE:
 *   - a file this site publishes  -> its route
 *   - an image                    -> the staged copy under the site root
 *   - anything else in the repo   -> the file on GitHub
 *
 * Absolute URLs and bare #anchors are left alone.
 */
import { visit } from 'unist-util-visit';

const REPO = 'https://github.com/graebe/neon-ingvy-audio-plugins/blob/main';

// The routes this site actually publishes, keyed by the repository path a
// content file would link to. Everything else goes to GitHub.
const ROUTES = new Map([
  ['plugins/trance-gate/README.md', 'plugins/trance-gate/'],
  ['plugins/spectrogram/README.md', 'plugins/spectrogram/'],
  ['plugins/trance-gate/docs/live.md', 'plugins/trance-gate/#live'],
  ['plugins/trance-gate/docs/schwung.md', 'plugins/trance-gate/#schwung'],
  ['plugins/spectrogram/docs/live.md', 'plugins/spectrogram/#live'],
  ['plugins/listen-in/README.md', 'plugins/listen-in/'],
  ['plugins/listen-in/docs/live.md', 'plugins/listen-in/#live'],
  ['plugins/side-chain/README.md', 'plugins/side-chain/'],
  ['plugins/side-chain/docs/live.md', 'plugins/side-chain/#live'],
  ['plugins/side-chain/docs/schwung.md', 'plugins/side-chain/#schwung'],
  ['engines/shared/crates/music-core/README.md', 'music-core/'],
  ['plugins/chord-detector/README.md', 'plugins/chord-detector/'],
  ['plugins/chord-detector/docs/live.md', 'plugins/chord-detector/#live'],
  ['plugins/loudness-meter/README.md', 'plugins/loudness-meter/'],
  ['plugins/loudness-meter/docs/live.md', 'plugins/loudness-meter/#live'],
  ['plugins/bit-crusher/README.md', 'plugins/bit-crusher/'],
  ['plugins/bit-crusher/docs/live.md', 'plugins/bit-crusher/#live'],
  ['plugins/bit-crusher/docs/schwung.md', 'plugins/bit-crusher/#schwung'],
  ['plugins/vocalize/README.md', 'plugins/vocalize/'],
  ['plugins/vocalize/docs/live.md', 'plugins/vocalize/#live'],
  ['plugins/vocalize/docs/schwung.md', 'plugins/vocalize/#schwung'],
  ['plugins/filter-designer/README.md', 'plugins/filter-designer/'],
  ['plugins/filter-designer/docs/live.md', 'plugins/filter-designer/#live'],
  ['plugins/filter-designer/docs/schwung.md', 'plugins/filter-designer/#schwung'],
  ['plugins/filter-designer/docs/filters.md', 'plugins/filter-designer/#filters'],
  ['plugins/high-pass/README.md', 'plugins/high-pass/'],
  ['plugins/high-pass/docs/live.md', 'plugins/high-pass/#live'],
  ['plugins/high-pass/docs/schwung.md', 'plugins/high-pass/#schwung'],
  ['plugins/low-pass/README.md', 'plugins/low-pass/'],
  ['plugins/low-pass/docs/live.md', 'plugins/low-pass/#live'],
  ['plugins/low-pass/docs/schwung.md', 'plugins/low-pass/#schwung'],
  ['plugins/band-pass/README.md', 'plugins/band-pass/'],
  ['plugins/band-pass/docs/live.md', 'plugins/band-pass/#live'],
  ['plugins/band-pass/docs/schwung.md', 'plugins/band-pass/#schwung'],
  ['plugins/notch/README.md', 'plugins/notch/'],
  ['plugins/notch/docs/live.md', 'plugins/notch/#live'],
  ['plugins/notch/docs/schwung.md', 'plugins/notch/#schwung'],
  ['plugins/bell/README.md', 'plugins/bell/'],
  ['plugins/bell/docs/live.md', 'plugins/bell/#live'],
  ['plugins/bell/docs/schwung.md', 'plugins/bell/#schwung'],
  ['plugins/low-shelf/README.md', 'plugins/low-shelf/'],
  ['plugins/low-shelf/docs/live.md', 'plugins/low-shelf/#live'],
  ['plugins/low-shelf/docs/schwung.md', 'plugins/low-shelf/#schwung'],
  ['plugins/high-shelf/README.md', 'plugins/high-shelf/'],
  ['plugins/high-shelf/docs/live.md', 'plugins/high-shelf/#live'],
  ['plugins/high-shelf/docs/schwung.md', 'plugins/high-shelf/#schwung'],
  ['plugins/tilt/README.md', 'plugins/tilt/'],
  ['plugins/tilt/docs/live.md', 'plugins/tilt/#live'],
  ['plugins/tilt/docs/schwung.md', 'plugins/tilt/#schwung'],
  ['plugins/all-pass/README.md', 'plugins/all-pass/'],
  ['plugins/all-pass/docs/live.md', 'plugins/all-pass/#live'],
  ['plugins/all-pass/docs/schwung.md', 'plugins/all-pass/#schwung'],
  ['apps/sound-analysis/README.md', 'apps/sound-analysis/'],
  ['apps/sound-analysis/docs/live.md', 'apps/sound-analysis/#live'],
  ['apps/sound-analysis/docs/problems.md', 'apps/sound-analysis/#problems'],
  ['CHANGELOG.md', 'changelog/'],
  ['README.md', ''],
  ['THIRD_PARTY_LICENSES.md', 'licences/'],
  ['LICENSE', 'licences/'],
]);

/* Resolve a link relative to the file it appears in, as a repo-root path. */
const resolve = (from, target) => {
  const parts = from.split('/').slice(0, -1);
  for (const seg of target.split('/')) {
    if (seg === '.' || seg === '') continue;
    if (seg === '..') parts.pop();
    else parts.push(seg);
  }
  return parts.join('/');
};

export default function remarkRepoUrls() {
  return (tree, file) => {
    // The repo-root path of the file being rendered, e.g.
    // "plugins/trance-gate/docs/live.md".
    const self = (file.history?.[0] ?? '').split('/neon-ingvy-audio-plugins/').pop() ?? '';
    const base = (import.meta.env?.BASE_URL ?? '/neon-ingvy-audio-plugins/').replace(/\/*$/, '/');

    visit(tree, ['link', 'image'], (node) => {
      const url = node.url ?? '';
      if (!url || /^[a-z]+:/i.test(url) || url.startsWith('#') || url.startsWith('/')) return;

      const [path, hash = ''] = url.split('#');
      const full = resolve(self, path);

      if (ROUTES.has(full)) {
        const route = ROUTES.get(full);
        // A link that already carries its own anchor keeps it; otherwise the
        // route's own anchor (if any) stands.
        node.url = hash ? `${base}${route.split('#')[0]}#${hash}` : `${base}${route}`;
        return;
      }

      if (full.startsWith('docs/media/')) {
        node.url = `${base}${full.slice('docs/'.length)}`;
        return;
      }

      node.url = `${REPO}/${full}${hash ? `#${hash}` : ''}`;
    });
  };
}
