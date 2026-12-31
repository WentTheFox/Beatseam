import { definePasskeysConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

definePasskeysConformance(createRustBackend());
