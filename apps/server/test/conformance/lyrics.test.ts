import { defineLyricsConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineLyricsConformance(createTsBackend());
