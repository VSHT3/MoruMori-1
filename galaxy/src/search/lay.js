// Asks lay-worker.js for the tree of a trace.

/** Resolves to { tree, layout, data } as from mergeTrace, layoutTree and TreeData. */
export function lay(trace) {
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./lay-worker.js', import.meta.url), { type: 'module' });
    const end = (settle, value) => {
      worker.terminate();
      settle(value);
    };
    worker.onmessage = ({ data }) => end(resolve, { ...data, tree: { ...data.tree, trace } });
    worker.onerror = (event) => end(reject, new Error(event.message || 'The search could not be laid out'));
    worker.postMessage(trace);
  });
}
