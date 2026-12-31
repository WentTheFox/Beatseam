import { defineHttpHardeningConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineHttpHardeningConformance(createRustBackend());
