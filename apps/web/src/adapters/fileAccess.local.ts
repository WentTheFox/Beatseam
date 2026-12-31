import type { DirectoryEntry, FileAccess, FileAccessCallOptions, FileRef, GrantedRoot } from '@beatseam/core';
import { createFileAccess } from './fileAccess';

// Root and file ids carry a "local::" prefix. It dates from when the web app also read folders straight off the server,
// and stays because saved libraries and playback state name their roots and tracks by these ids. "::" rather than
// ":" keeps it apart from the single colon a file name may hold.
const PREFIX = 'local::';

function inner(id: string): string {
  if (!id.startsWith(PREFIX)) throw new Error(`Not a folder on this device: "${id}"`);
  return id.slice(PREFIX.length);
}

function outerFile(file: FileRef): FileRef {
  const [rootId] = file.id.split(':');
  return { ...file, id: `${PREFIX}${rootId}:${file.relativePath}` };
}

/** The browser's File System Access API folders, under the ids the app has always stored them by. */
export function createLocalFileAccess(): FileAccess {
  const browser = createFileAccess();
  const innerFile = (ref: FileRef): FileRef => ({ ...ref, id: inner(ref.id).split(':')[0]! });

  return {
    async requestRoot(kind?: 'library' | 'lyrics'): Promise<GrantedRoot | null> {
      const root = await browser.requestRoot(kind);
      return root ? { ...root, id: PREFIX + root.id } : null;
    },

    async listGrantedRoots(): Promise<GrantedRoot[]> {
      return (await browser.listGrantedRoots()).map((root) => ({ ...root, id: PREFIX + root.id }));
    },

    async revokeRoot(rootId: string): Promise<void> {
      await browser.revokeRoot(inner(rootId));
    },

    async listDirectory(rootId: string, relativePath?: string, opts?: FileAccessCallOptions): Promise<DirectoryEntry[]> {
      const entries = await browser.listDirectory(inner(rootId), relativePath, opts);
      return entries.map((entry) => (entry.type === 'file' && entry.file ? { ...entry, file: outerFile(entry.file) } : entry));
    },

    async readFileBytes(ref: FileRef, opts?: FileAccessCallOptions): Promise<ArrayBuffer> {
      return browser.readFileBytes(innerFile(ref), opts);
    },

    async readFileText(ref: FileRef, opts?: FileAccessCallOptions): Promise<string> {
      return browser.readFileText(innerFile(ref), opts);
    },

    async writeFileText(rootId: string, relativePath: string, contents: string): Promise<void> {
      return browser.writeFileText(inner(rootId), relativePath, contents);
    },
  };
}
