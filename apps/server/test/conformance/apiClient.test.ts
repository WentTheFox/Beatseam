import { defineApiClientConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineApiClientConformance(createTsBackend());
