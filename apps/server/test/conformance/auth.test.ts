import { defineAuthConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineAuthConformance(createTsBackend());
