import { defineSyncConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineSyncConformance(createTsBackend());
