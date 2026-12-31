import { defineLibraryConformance } from '@beatseam/conformance';
import { createRustBackend } from './rustBackend.js';

defineLibraryConformance(createRustBackend());
