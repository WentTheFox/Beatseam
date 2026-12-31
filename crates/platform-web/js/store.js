// The page's end of store-worker.js: each statement is a message, answered by one with the same id.
export function openStore() {
  return new Promise((resolve, reject) => {
    const worker = new Worker('/store-worker.js', { type: 'module' });
    const waiting = new Map();
    let next = 0;
    const run = (sql, params) =>
      new Promise((done, failed) => {
        const id = ++next;
        waiting.set(id, { done, failed });
        worker.postMessage({ id, sql, params });
      });
    // Let go of the database as the page goes. A page brought back from the browser's cache has to start over.
    addEventListener('pagehide', () => worker.terminate());
    addEventListener('pageshow', (event) => event.persisted && location.reload());
    worker.onerror = (event) => {
      const error = new Error(event.message || 'the storage worker did not load');
      reject(error);
      for (const { failed } of waiting.values()) failed(error);
      waiting.clear();
    };
    worker.onmessage = ({ data }) => {
      if ('ready' in data) {
        if (data.ready) resolve({ run, persistent: data.persistent });
        else reject(new Error(data.error));
        return;
      }
      const { done, failed } = waiting.get(data.id);
      waiting.delete(data.id);
      if ('error' in data) failed(new Error(data.error));
      else done(data.rows);
    };
  });
}
