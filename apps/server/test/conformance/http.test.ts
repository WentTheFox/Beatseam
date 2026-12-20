import { defineHttpHardeningConformance } from '@beatseam/conformance';
import { createTsBackend } from './tsBackend.js';

defineHttpHardeningConformance(createTsBackend());
