// The library database, in a worker because OPFS only gives synchronous file access there. It runs the statements the Rust
// store sends, one at a time and in the order they arrive.
import sqlite3InitModule from './sqlite/index.mjs';

// Only one worker can hold the database. A reload starts the new page's before the old one is gone, so wait for the lock;
// a tab that is staying open answers on the channel that it has it, and then there is nothing to wait for.
function takeLock() {
  const channel = new BroadcastChannel('beatseam-library');
  const giveUp = new AbortController();
  return new Promise((taken, refused) => {
    channel.onmessage = ({ data }) => data === 'held' && giveUp.abort();
    navigator.locks
      .request('beatseam-library', { signal: giveUp.signal }, () => {
        channel.onmessage = ({ data }) => data === 'who' && channel.postMessage('held');
        taken();
        // Held until the worker ends.
        return new Promise(() => {});
      })
      .catch(refused);
    channel.postMessage('who');
  });
}

async function open() {
  const sqlite3 = await sqlite3InitModule();
  try {
    await takeLock();
    const pool = await sqlite3.installOpfsSAHPoolVfs({ name: 'beatseam' });
    return { db: new pool.OpfsSAHPoolDb('/beatseam.db'), persistent: true };
  } catch (error) {
    // Another tab has it, or the browser has no OPFS: this one keeps its library until it closes.
    console.warn('Beatseam: the library will not be saved in this tab.', error);
    return { db: new sqlite3.oo1.DB(':memory:'), persistent: false };
  }
}

const opened = open();
opened.then(
  ({ persistent }) => postMessage({ ready: true, persistent }),
  (error) => postMessage({ ready: false, error: String(error) }),
);

onmessage = async ({ data: { id, sql, params } }) => {
  try {
    const { db } = await opened;
    const rows = db.exec({ sql, bind: params.length ? params : undefined, rowMode: 'array', returnValue: 'resultRows' });
    postMessage({ id, rows });
  } catch (error) {
    postMessage({ id, error: String(error) });
  }
};
