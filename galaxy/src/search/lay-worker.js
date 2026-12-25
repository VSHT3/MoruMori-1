// Lays out a search beside the page: from the trace to everything that is drawn.

import { TreeData } from '../gl/tree.js';
import { layoutTree } from './layout.js';
import { mergeTrace } from './trace.js';
import { findTwins } from './twins.js';

/** All buffers in it, each once, to hand them over instead of copying them. */
function buffersIn(value, found = new Set()) {
  if (ArrayBuffer.isView(value)) found.add(value.buffer);
  else if (value && typeof value === 'object') for (const part of Object.values(value)) buffersIn(part, found);
  return found;
}

self.onmessage = ({ data: trace }) => {
  const merged = mergeTrace(trace);
  const layout = layoutTree(merged);
  merged.twins = findTwins(merged);
  const { tree: _, layout: __, ...data } = new TreeData(merged, layout);
  // The page has the trace.
  const { trace: ___, ...tree } = merged;
  const laid = { tree, layout, data };
  self.postMessage(laid, [...buffersIn(laid)]);
};
