import { definePasskeysConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

definePasskeysConformance(createTsBackend());
