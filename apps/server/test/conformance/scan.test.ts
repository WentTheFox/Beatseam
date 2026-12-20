import { defineScanConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineScanConformance(createTsBackend());
