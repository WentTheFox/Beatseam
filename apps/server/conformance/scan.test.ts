import { defineScanConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineScanConformance(createRustBackend());
