import { defineSyncConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineSyncConformance(createRustBackend());
