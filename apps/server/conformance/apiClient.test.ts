import { defineApiClientConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineApiClientConformance(createRustBackend());
