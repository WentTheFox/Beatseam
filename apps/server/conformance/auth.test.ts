import { defineAuthConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineAuthConformance(createRustBackend());
