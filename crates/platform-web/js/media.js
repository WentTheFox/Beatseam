// The browser's media keys and "now playing" display (the Media Session API). The page plays through Web Audio alone, so
// whether the browser shows its own widget for it is up to the browser.
export function mediaSession(onCommand) {
  const session = navigator.mediaSession;
  if (!session) return undefined;
  const handle = (action, run) => {
    try {
      session.setActionHandler(action, run);
    } catch {
      // This browser doesn't have that button.
    }
  };
  handle('play', () => onCommand('play', 0));
  handle('pause', () => onCommand('pause', 0));
  handle('stop', () => onCommand('pause', 0));
  handle('nexttrack', () => onCommand('next', 0));
  handle('previoustrack', () => onCommand('previous', 0));
  handle('seekforward', (e) => onCommand('forward', e.seekOffset ?? 0));
  handle('seekbackward', (e) => onCommand('backward', e.seekOffset ?? 0));
  handle('seekto', (e) => e.seekTime != null && onCommand('seekto', e.seekTime));
  return {
    describe(title, artist) {
      session.metadata = new MediaMetadata({ title, artist });
    },
    position(duration, position, playing) {
      session.playbackState = playing ? 'playing' : 'paused';
      // Throws unless the duration is known.
      if (duration > 0 && Number.isFinite(duration)) {
        session.setPositionState({ duration, position: Math.min(Math.max(position, 0), duration), playbackRate: 1 });
      }
    },
    clear() {
      session.metadata = null;
      session.playbackState = 'none';
    },
  };
}
