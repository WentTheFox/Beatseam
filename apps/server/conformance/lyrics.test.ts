import { defineLyricsConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineLyricsConformance(createRustBackend());
